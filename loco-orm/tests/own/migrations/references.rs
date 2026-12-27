//! What a reference is called and made of when the migration does not say.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Compat, TableNames};
use loco_orm::{Db, Dialect, Reflect};

use super::common::dbs;
use super::{down, run, up, F};

async fn index_names(db: &Db, table: &str) -> Vec<String> {
    let indexes = db.schema().indexes(table).await.unwrap();
    let mut names: Vec<_> = indexes.into_iter().map(|i| i.name).collect();
    names.sort();
    names
}

/// The key a foreign key points at does not name its column; the keys of a composite one do.
#[tokio::test]
async fn a_foreign_key_to_another_key_is_from_the_same_column() {
    for db in dbs("own_ref_pk").await {
        up(&db, 1, |s| {
            s.create_table("people", |t| {
                t.id();
                t.string("uuid");
                t.unique("uuid");
                t.unique(["uuid", "id"]);
            });
            s.create_table("dogs", |t| {
                t.id();
                t.string("person_id").null();
            });
            s.add_foreign_key("dogs", "people").primary_key("uuid");
            s.create_table("cats", |t| {
                t.id();
                t.string("person_uuid").null();
                t.bigint("person_id").null();
                t.foreign_key("people").primary_key(["uuid", "id"]);
            });
        })
        .await
        .unwrap();
        let dogs = db.schema().foreign_keys("dogs").await.unwrap();
        assert_eq!(dogs[0].columns, ["person_id"], "{:?}", db.dialect());
        assert_eq!(dogs[0].primary_keys, ["uuid"]);
        let cats = db.schema().foreign_keys("cats").await.unwrap();
        assert_eq!(cats[0].columns, ["person_uuid", "person_id"]);
        up(&db, 2, |s| {
            s.remove_foreign_key("dogs", "people").primary_key("uuid");
        })
        .await
        .unwrap();
        assert!(db.schema().foreign_keys("dogs").await.unwrap().is_empty());
    }
}

fn testings(s: &mut Schema) {
    s.create_table("testings", |t| {
        t.id();
    });
}

/// Tables with a polymorphic reference added in each of the three ways, by a migration of the version.
#[derive(Clone, Copy)]
struct Versioned(Compat);

impl Change for Versioned {
    fn change(&self, s: &mut Schema) {
        s.compat(self.0);
        s.create_table("made", |t| {
            t.morph("widget").null();
        });
        for name in ["changed", "added"] {
            s.create_table(name, |t| {
                t.string("name");
            });
        }
        s.change_table("changed", |t| {
            t.morph("widget").null();
        });
        s.add_morph("added", "widget", |m| {
            m.null();
        });
    }
}

/// The three ways to add a polymorphic reference make the same columns and index.
#[tokio::test]
async fn a_polymorphic_reference_is_the_same_however_it_is_added() {
    let versions = [
        (Compat::V4_2, None),
        (Compat::V5_0, Some("_on_widget_type_and_widget_id")),
        (Compat::V6_0, Some("_on_widget_type_and_widget_id")),
        (Compat::V6_1, Some("_on_widget")),
        (Compat::Current, Some("_on_widget")),
    ];
    for db in dbs("own_ref_morph").await {
        for (compat, index) in versions {
            let change = Versioned(compat);
            let migrator = || Migrator::new(&db, Migrations::new().add(1, "all", change));
            migrator().up().await.unwrap();
            for table in ["made", "changed", "added"] {
                let at = format!("{:?} {compat:?} {table}", db.dialect());
                let want: Vec<_> = index
                    .iter()
                    .map(|on| format!("index_{table}{on}"))
                    .collect();
                assert_eq!(index_names(&db, table).await, want, "{at}");
                let id = db.schema().column(table, "widget_id").await.unwrap();
                let ty = if db.dialect() == Dialect::Sqlite || compat <= Compat::V5_0 {
                    "integer"
                } else {
                    "bigint"
                };
                assert_eq!(id.unwrap().sql_type.to_lowercase(), ty, "{at}");
            }
            migrator().down(1).await.unwrap();
        }
    }
}

/// `add_morph` once named the index after its columns: a database that has it can still go back.
#[tokio::test]
async fn an_index_under_its_earlier_name_is_dropped() {
    for db in dbs("own_ref_earlier").await {
        up(&db, 1, testings).await.unwrap();
        let add: fn(&mut Schema) = |s| s.add_morph("testings", "widget", |_| {});
        up(&db, 2, add).await.unwrap();
        run(&db, "DROP INDEX index_testings_on_widget").await;
        run(
            &db,
            "CREATE INDEX index_testings_on_widget_type_and_widget_id \
             ON testings (widget_type, widget_id)",
        )
        .await;
        down(&db, 2, add).await.unwrap();
        assert!(!db
            .schema()
            .column_exists("testings", "widget_id")
            .await
            .unwrap());
        assert!(index_names(&db, "testings").await.is_empty());
    }
}

/// A table name prefix is in the index name, as in the other names a table gives.
#[tokio::test]
async fn a_prefix_is_in_the_name_of_the_index() {
    for db in dbs("own_ref_prefix").await {
        let all = Migrations::new().add(
            1,
            "all",
            F(|s: &mut Schema| {
                s.create_table("testings", |t| {
                    t.morph("widget");
                });
                s.add_morph("testings", "gizmo", |m| {
                    m.null();
                });
            }),
        );
        let all = all.table_names(&TableNames::new("p_", "_s"));
        Migrator::new(&db, all).up().await.unwrap();
        assert_eq!(
            index_names(&db, "p_testings_s").await,
            [
                "index_p_testings_s_on_gizmo",
                "index_p_testings_s_on_widget"
            ],
            "{:?}",
            db.dialect()
        );
    }
}

/// Rails `add_reference :posts, :owner, polymorphic: true, type: :integer`.
#[tokio::test]
async fn the_key_of_a_polymorphic_reference_has_any_type() {
    for db in dbs("own_ref_key").await {
        let both: fn(&mut Schema) = |s| {
            testings(s);
            s.add_morph("testings", "owner", |m| {
                m.null().key(|c| {
                    c.small_integer().default(7);
                });
            });
        };
        up(&db, 1, both).await.unwrap();
        let column = async |name| db.schema().column("testings", name).await.unwrap();
        let id = column("owner_id").await.unwrap();
        assert_eq!(id.sql_type.to_lowercase(), "smallint", "{:?}", db.dialect());
        assert!(id.null && id.default.is_some());
        assert!(column("owner_type").await.unwrap().null);
        down(&db, 1, both).await.unwrap();
    }
}

fn notes(s: &mut Schema) {
    s.create_table("people", |t| {
        t.id();
        t.string("code");
        t.unique("code");
    });
    s.create_table("notes", |t| {
        t.id();
        t.references("author_id", "people")
            .index_with(|i| {
                i.name("by_author").unique();
            })
            .key(|c| {
                c.string();
            })
            .foreign_key(true)
            .primary_key("code");
        t.morph("subject").index_with(|i| {
            i.name("by_subject");
        });
    });
}

fn more_references(s: &mut Schema) {
    s.add_reference("notes", "editor_id", "people")
        .null()
        .index_with(|i| {
            i.name("by_editor").unique();
        });
    s.add_morph("notes", "place", |m| {
        m.null().index_with(|i| {
            i.name("by_place").unique();
        });
    });
}

/// The index of a reference takes any index option, and its key another column, up and down.
#[tokio::test]
async fn a_reference_takes_the_options_of_its_index_and_key() {
    for db in dbs("own_ref_options").await {
        up(&db, 1, notes).await.unwrap();
        up(&db, 2, more_references).await.unwrap();
        let mut indexes: Vec<_> = db
            .schema()
            .indexes("notes")
            .await
            .unwrap()
            .into_iter()
            .map(|i| (i.name, i.columns.join(","), i.unique))
            .collect();
        indexes.sort();
        let wanted = [
            ("by_author", "author_id", true),
            ("by_editor", "editor_id", true),
            ("by_place", "place_type,place_id", true),
            ("by_subject", "subject_type,subject_id", false),
        ];
        let wanted = wanted.map(|(name, on, unique)| (name.to_owned(), on.to_owned(), unique));
        assert_eq!(indexes, wanted, "{:?}", db.dialect());
        let keys = db.schema().foreign_keys("notes").await.unwrap();
        assert_eq!(keys[0].columns, ["author_id"]);
        assert_eq!(keys[0].primary_keys, ["code"]);
        down(&db, 2, more_references).await.unwrap();
        assert_eq!(index_names(&db, "notes").await, ["by_author", "by_subject"]);
    }
}

/// As in Rails, the column takes its indexes along: one that is missing, has another name or stands
/// beside a second one stops no removal. The way back makes the reference as it is given.
#[tokio::test]
async fn a_reference_is_removed_whatever_its_index() {
    type Removal = (&'static str, fn(&mut Schema));
    let removals: [Removal; 8] = [
        ("remove_reference", |s| {
            s.remove_reference("tickets", "order_id", "orders");
        }),
        ("if_exists", |s| {
            s.remove_reference("tickets", "order_id", "orders")
                .if_exists();
        }),
        ("with a key", |s| {
            s.remove_reference("tickets", "order_id", "orders")
                .foreign_key(true);
        }),
        ("index_with", |s| {
            s.remove_reference("tickets", "order_id", "orders")
                .index_with(|i| {
                    i.name("by_order");
                });
        }),
        ("change_table", |s| {
            s.change_table("tickets", |t| {
                t.remove_reference("order_id", "orders");
            });
        }),
        ("after a statement", |s| {
            s.execute_with_down("DROP INDEX IF EXISTS one", "SELECT 1");
            s.remove_reference("tickets", "order_id", "orders");
        }),
        ("remove_morph", |s| {
            s.remove_morph("tickets", "order", |_| {})
        }),
        ("remove_column_with", |s| {
            s.remove_column_with("tickets", "order_id", |c| {
                c.bigint().index();
            });
        }),
    ];
    let indexes: [&[&str]; 4] = [
        &[],
        &["CREATE INDEX idx_tickets_order ON tickets (order_id)"],
        &[
            "CREATE INDEX one ON tickets (order_id)",
            "CREATE INDEX two ON tickets (order_id)",
        ],
        &["CREATE INDEX wide ON tickets (order_type, order_id, title)"],
    ];
    for db in dbs("own_ref_any_index").await {
        for (what, remove) in removals {
            for made in indexes {
                let at = format!("{:?} {what} {made:?}", db.dialect());
                run(&db, "DROP TABLE IF EXISTS tickets").await;
                run(&db, "DROP TABLE IF EXISTS orders").await;
                run(&db, "CREATE TABLE orders (id bigint PRIMARY KEY)").await;
                run(
                    &db,
                    "CREATE TABLE tickets (id bigint PRIMARY KEY, title text, order_type varchar, \
                     order_id bigint REFERENCES orders (id))",
                )
                .await;
                for sql in made {
                    run(&db, sql).await;
                }
                if let Err(error) = up(&db, 1, remove).await {
                    panic!("{at}: {error}");
                }
                let has = db.schema().column_exists("tickets", "order_id").await;
                assert!(!has.unwrap(), "{at}");
                for index in db.schema().indexes("tickets").await.unwrap() {
                    assert!(!index.columns.contains(&"order_id".to_owned()), "{at}");
                }
                if let Err(error) = down(&db, 1, remove).await {
                    panic!("{at}, back: {error}");
                }
                let has = db.schema().column_exists("tickets", "order_id").await;
                assert!(has.unwrap(), "{at}");
                let back = db.schema().indexes("tickets").await.unwrap();
                let whole = back
                    .iter()
                    .any(|i| i.columns.contains(&"order_id".to_owned()));
                // `if_exists` gives back what it took.
                assert!(whole || what == "if_exists", "{at}: {back:?}");
                run(&db, "DELETE FROM schema_migrations").await;
            }
        }
    }
}
