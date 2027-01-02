//! `if_exists` and `if_not_exists`: a step skipped on the way up is not undone on the way down, and
//! what a migration sees of the schema while it is written.
use std::cell::RefCell;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::Reflect;
use loco_orm::migrate::{Event, TableNames};
use loco_orm::Db;

use super::common::{dbs, pg, sqlite, F};
use super::{down, up};

thread_local! {
    static SEEN: RefCell<Vec<(&'static str, bool)>> = const { RefCell::new(Vec::new()) };
}

fn wrong() -> Vec<&'static str> {
    let seen = SEEN.take();
    assert!(!seen.is_empty());
    let wrong = seen.into_iter().filter(|(_, ok)| !ok);
    wrong.map(|(what, _)| what).collect()
}

/// `books` with a column, its index and a foreign key.
fn library(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
    });
    s.create_table("books", |t| {
        t.id();
        t.string("title").null();
        t.index("title");
        t.references("author_id", "authors")
            .null()
            .foreign_key(true);
        t.index(["title", "author_id"]);
    });
}

/// A change that runs outside a transaction.
struct Alone(fn(&mut Schema));

impl Change for Alone {
    fn change(&self, s: &mut Schema) {
        (self.0)(s);
    }

    fn transactional(&self) -> bool {
        false
    }
}

/// What is on `books`: its columns, its indexes, its foreign keys.
async fn books(db: &Db) -> (Vec<String>, Vec<Vec<String>>, usize) {
    let schema = db.schema();
    let columns = schema.columns("books").await.unwrap();
    let mut columns: Vec<_> = columns.into_iter().map(|c| c.name.to_string()).collect();
    columns.sort();
    let indexes = schema.indexes("books").await.unwrap();
    let mut indexes: Vec<Vec<String>> = indexes
        .into_iter()
        .map(|i| i.columns.iter().map(ToString::to_string).collect())
        .collect();
    indexes.sort();
    let keys = schema.foreign_keys("books").await.unwrap().len();
    (columns, indexes, keys)
}

/// Each change finds its work done already, so neither way changes anything.
#[tokio::test]
async fn a_step_that_was_skipped_is_not_undone() {
    type Call = (&'static str, fn(&mut Schema));
    let calls: [Call; 8] = [
        ("add_column", |s| {
            s.add_column_if_not_exists("books", "title", |c| {
                c.string().null().index();
            });
        }),
        ("add_index", |s| {
            s.add_index("books", "title").if_not_exists();
        }),
        ("add_foreign_key", |s| {
            s.add_foreign_key("books", "authors").if_not_exists();
        }),
        ("add_reference", |s| {
            s.add_reference("books", "author_id", "authors")
                .foreign_key(true)
                .if_not_exists();
        }),
        ("create_table", |s| {
            s.create_table_if_not_exists("books", |t| {
                t.id();
            });
        }),
        ("remove_index", |s| {
            s.remove_index("books", "author_id_2").if_exists();
        }),
        ("remove_foreign_key", |s| {
            s.remove_foreign_key("books", "shops").if_exists();
        }),
        ("remove_reference", |s| {
            s.remove_reference("books", "shop_id", "shops")
                .foreign_key(true)
                .if_exists();
        }),
    ];
    for db in dbs("own_mg_skipped").await {
        up(&db, 1, library).await.unwrap();
        let before = books(&db).await;
        for (version, (name, call)) in (2..).zip(calls) {
            let both = || {
                Migrations::new()
                    .add(1, "change", F(library))
                    .add(version, "again", F(call))
            };
            let done = Migrator::new(&db, both()).up().await;
            assert_eq!(done.unwrap().len(), 1, "{name}");
            assert_eq!(books(&db).await, before, "{:?}: {name} up", db.dialect());
            let undone = Migrator::new(&db, both()).down(1).await;
            assert_eq!(undone.unwrap().len(), 1, "{name}");
            assert_eq!(books(&db).await, before, "{:?}: {name} down", db.dialect());
        }
    }
}

/// The same calls on a table without those parts add them, and the way back removes them again.
#[tokio::test]
async fn a_step_that_was_not_skipped_is_undone() {
    fn bare(s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
        });
        s.create_table("books", |t| {
            t.id();
        });
    }
    fn more(s: &mut Schema) {
        s.add_column_if_not_exists("books", "title", |c| {
            c.string().null().index();
        });
        s.add_reference("books", "author_id", "authors")
            .null()
            .foreign_key(true)
            .if_not_exists();
        s.add_index("books", ["title", "author_id"]).if_not_exists();
    }
    for db in dbs("own_mg_unskipped").await {
        up(&db, 1, bare).await.unwrap();
        let before = books(&db).await;
        let both = || {
            Migrations::new()
                .add(1, "change", F(bare))
                .add(2, "more", F(more))
        };
        Migrator::new(&db, both()).up().await.unwrap();
        let (columns, indexes, keys) = books(&db).await;
        assert_eq!(columns, ["author_id", "id", "title"]);
        assert_eq!(
            indexes,
            [vec!["author_id"], vec!["title"], vec!["title", "author_id"]]
        );
        assert_eq!(keys, 1);
        Migrator::new(&db, both()).down(1).await.unwrap();
        assert_eq!(books(&db).await, before, "{:?}", db.dialect());
    }
}

/// A body that asks `column_exists` and the like is undone by what it found when it ran: what it
/// made goes, what was there stays.
#[tokio::test]
async fn a_body_that_asks_is_undone_by_what_it_found() {
    fn bare(s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
        });
        s.create_table("books", |t| {
            t.id();
        });
    }
    fn with_title(s: &mut Schema) {
        bare(s);
        s.add_column("books", "title", |c| _ = c.string().null());
    }
    fn asks(s: &mut Schema) {
        s.change_table("books", |t| {
            if !t.column_exists("title") {
                t.string("title").null();
            }
            if !t.index_exists("title") {
                t.index("title");
            }
            if !t.column_exists("author_id") {
                t.references("author_id", "authors").null();
            }
            if !t.foreign_key_exists("authors") {
                t.foreign_key("authors");
            }
            if !t.check_constraint_exists("named") {
                t.check_constraint("named", "title <> ''");
            }
        });
        if !s.column_exists("authors", "name") {
            s.add_column("authors", "name", |c| _ = c.string().null());
        }
        if s.column_exists("authors", "name") && !s.index_exists("authors", "name") {
            s.add_index("authors", "name");
        }
    }
    fn later(s: &mut Schema) {
        s.add_column("books", "pages", |c| _ = c.integer().null());
    }
    async fn all(db: &Db) -> (Vec<String>, Vec<Vec<String>>, usize, usize, usize) {
        let (columns, indexes, keys) = books(db).await;
        let checks = db.schema().check_constraints("books").await.unwrap().len();
        let authors = db.schema().columns("authors").await.unwrap().len();
        (columns, indexes, keys, checks, authors)
    }
    for db in dbs("own_mg_asks").await {
        for first in [bare, with_title] {
            for transactional in [true, false] {
                let list = || {
                    let all = Migrations::new().add(1, "first", F(first));
                    let all = if transactional {
                        all.add(2, "asks", F(asks))
                    } else {
                        all.add(2, "asks", Alone(asks))
                    };
                    all.add(3, "later", F(later))
                };
                let case = format!("{:?} {transactional}", db.dialect());
                let run = || Migrator::new(&db, list());
                run().up_to(1).await.unwrap();
                let before = all(&db).await;
                run().up().await.unwrap();
                let after = all(&db).await;
                assert_eq!(after.0, ["author_id", "id", "pages", "title"], "{case}");
                assert_eq!((after.2, after.3, after.4), (1, 1, 2), "{case}");
                run().down(2).await.unwrap();
                assert_eq!(all(&db).await, before, "{case}");
                // And again, from the top.
                run().up().await.unwrap();
                assert_eq!(all(&db).await, after, "{case}");
                run().down(3).await.unwrap();
            }
        }
    }
}

/// Without a record of the answers the way back says that it went by the database.
#[tokio::test]
async fn a_body_that_asks_says_when_nothing_was_recorded() {
    fn asks(s: &mut Schema) {
        if !s.column_exists("books", "pages") {
            s.add_column("books", "pages", |c| _ = c.integer().null());
        }
    }
    for db in dbs("own_mg_asks_unrecorded").await {
        let list = || {
            Migrations::new()
                .add(1, "library", F(library))
                .add(2, "asks", F(asks))
        };
        Migrator::new(&db, list()).up().await.unwrap();
        loco_orm::raw::execute("UPDATE schema_migrations SET conditional_operations = NULL")
            .run()
            .on(&db)
            .await
            .unwrap();
        let said = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let heard = said.clone();
        Migrator::new(&db, list())
            .on_event(move |event| {
                if let Event::ObjectLeft { object, .. } = event {
                    heard.lock().unwrap().push(object.clone());
                }
            })
            .down(1)
            .await
            .unwrap();
        assert_eq!(*said.lock().unwrap(), ["whether books has column pages"]);
        assert!(books(&db).await.0.contains(&"pages".to_owned()));
    }
}

/// `if_exists` and `if_not_exists` do nothing inside `change_table`, so they are refused with a hint.
#[test]
fn change_table_refuses_a_conditional_option() {
    let refused = |call: fn(&mut Schema)| {
        let one = Migrations::new().add(1, "one", F(call));
        one.recorded(1, Direction::Up).unwrap_err().to_string()
    };
    let adds: [fn(&mut Schema); 3] = [
        |s| {
            s.change_table("books", |t| {
                t.references("author_id", "authors").if_not_exists();
            });
        },
        |s| {
            s.change_table("books", |t| {
                t.index("a").if_not_exists();
            });
        },
        |s| {
            s.change_table("books", |t| {
                t.foreign_key("authors").if_not_exists();
            });
        },
    ];
    let removes: [fn(&mut Schema); 3] = [
        |s| {
            s.change_table("books", |t| {
                t.remove_reference("author_id", "authors").if_exists();
            });
        },
        |s| {
            s.change_table("books", |t| {
                t.remove_index("a").if_exists();
            });
        },
        |s| {
            s.change_table("books", |t| {
                t.remove_foreign_key("authors").if_exists();
            });
        },
    ];
    for (calls, option, word) in [
        (adds, "if_not_exists", "unless"),
        (removes, "if_exists", "if"),
    ] {
        for call in calls {
            let said = refused(call);
            assert!(
                said.contains(&format!("Option {option} will be ignored")),
                "{said}"
            );
            assert!(
                said.contains(&format!("`t.column(..) {word} t.column_exists?(..)`")),
                "{said}"
            );
        }
    }
    let plain = Migrations::new().add(
        1,
        "one",
        F(|s| {
            s.change_table("books", |t| {
                t.references("author_id", "authors");
                t.index("a");
                t.foreign_key("shops");
            });
        }),
    );
    plain.recorded(1, Direction::Up).unwrap();
}

/// `t.column_exists` answers for the columns the block added, removed and renamed so far.
#[tokio::test]
async fn a_block_knows_the_columns_it_changed() {
    for db in dbs("own_mg_block_columns").await {
        up(&db, 1, |s| {
            s.create_table("books", |t| {
                t.id();
                t.string("title").null();
                t.timestamps();
                t.references("author_id", "authors")
                    .null()
                    .foreign_key(false);
                t.morph("owner").null();
            });
        })
        .await
        .unwrap();
        up(&db, 2, |s| {
            s.change_table("books", |t| {
                let mut seen = Vec::new();
                t.integer("pages").null();
                seen.push(("a new column", t.column_exists("pages")));
                t.rename("title", "name");
                seen.push(("the new name", t.column_exists("name")));
                seen.push(("not the old name", !t.column_exists("title")));
                t.rename("nothing", "something");
                seen.push(("no name for nothing", !t.column_exists("something")));
                t.remove_reference("author_id", "authors")
                    .foreign_key(false);
                seen.push(("no reference", !t.column_exists("author_id")));
                t.references("shop_id", "shops").null().foreign_key(false);
                seen.push(("a new reference", t.column_exists("shop_id")));
                t.remove_morph("owner");
                seen.push(("no owner", !t.column_exists("owner_id")));
                seen.push(("no kind of owner", !t.column_exists("owner_type")));
                t.morph("place").null();
                seen.push(("a place", t.column_exists("place_id")));
                seen.push(("a kind of place", t.column_exists("place_type")));
                t.remove("pages");
                seen.push(("no pages again", !t.column_exists("pages")));
                t.remove_timestamps();
                seen.push(("no created_at", !t.column_exists("created_at")));
                seen.push(("no updated_at", !t.column_exists("updated_at")));
                SEEN.set(seen);
                t.rename("something", "nothing");
            });
        })
        .await
        .unwrap_err();
        assert_eq!(wrong(), [""; 0], "{:?}", db.dialect());
        up(&db, 2, |s| {
            s.create_table("shops", |t| {
                t.id();
                let before = t.column_exists("created_at");
                t.timestamps();
                SEEN.set(vec![
                    ("not yet", !before),
                    ("created_at", t.column_exists("created_at")),
                    ("updated_at", t.column_exists("updated_at")),
                ]);
            });
        })
        .await
        .unwrap();
        assert_eq!(wrong(), [""; 0], "{:?}", db.dialect());
    }
}

/// So do `t.index_exists` and `t.foreign_key_exists`.
#[tokio::test]
async fn a_block_knows_the_indexes_and_keys_it_changed() {
    for db in dbs("own_mg_block_indexes").await {
        up(&db, 1, library).await.unwrap();
        up(&db, 2, |s| {
            s.create_table("shops", |t| {
                t.id();
            });
            s.change_table("books", |t| {
                let mut seen = Vec::new();
                t.remove_index("title");
                seen.push(("title gone", !t.index_exists("title")));
                seen.push(("both stay", t.index_exists(["title", "author_id"])));
                t.index(["author_id", "title"]);
                seen.push(("the other way", t.index_exists(["author_id", "title"])));
                t.references("shop_id", "shops").null().foreign_key(true);
                seen.push(("the index of a reference", t.index_exists("shop_id")));
                seen.push(("its key", t.foreign_key_exists("shops")));
                seen.push(("on its column", t.foreign_key_exists_on("shop_id")));
                t.references("town_id", "towns")
                    .null()
                    .index(false)
                    .foreign_key(false);
                seen.push(("no index when told", !t.index_exists("town_id")));
                seen.push(("no key when told", !t.foreign_key_exists("towns")));
                t.remove_reference("author_id", "authors").foreign_key(true);
                seen.push(("nor its index", !t.index_exists("author_id")));
                seen.push(("others stay", t.index_exists("shop_id")));
                seen.push(("nor its key", !t.foreign_key_exists("authors")));
                seen.push(("the other key stays", t.foreign_key_exists("shops")));
                t.remove_foreign_key("shops");
                seen.push(("the key gone", !t.foreign_key_exists("shops")));
                t.foreign_key("shops").column("shop_id");
                seen.push(("and back", t.foreign_key_exists_on("shop_id")));
                SEEN.set(seen);
            });
        })
        .await
        .ok();
        assert_eq!(wrong(), [""; 0], "{:?}", db.dialect());
    }
}

/// And `t.check_constraint_exists`, by the name given or the one made from the expression.
#[tokio::test]
async fn a_block_knows_the_checks_it_changed() {
    for db in dbs("own_mg_block_checks").await {
        up(&db, 1, |s| {
            s.create_table("books", |t| {
                t.id();
                t.integer("pages").null();
                t.check_constraint("some_pages", "pages > 0");
                t.check_constraint("not_too_many", "pages < 9999");
            });
        })
        .await
        .unwrap();
        up(&db, 2, |s| {
            s.change_table("books", |t| {
                let mut seen = vec![
                    ("there before", t.check_constraint_exists("some_pages")),
                    ("another", !t.check_constraint_exists("no_pages")),
                ];
                t.remove_check_constraint("some_pages", "pages > 0");
                seen.push(("gone", !t.check_constraint_exists("some_pages")));
                seen.push(("others stay", t.check_constraint_exists("not_too_many")));
                t.check_constraint("", "pages > 1");
                let made = "chk_rails_3271131d03";
                seen.push(("made name", t.check_constraint_exists(made)));
                SEEN.set(seen);
            });
        })
        .await
        .unwrap();
        assert_eq!(wrong(), [""; 0], "{:?}", db.dialect());
    }
}

/// Of several indexes the one named is renamed, and a change to one table is not taken for one to another.
#[tokio::test]
async fn a_migration_knows_which_table_and_index_it_changed() {
    for db in dbs("own_mg_schema_others").await {
        up(&db, 1, |s| {
            library(s);
            s.create_table("films", |t| {
                t.id();
                t.integer("pages").null();
                t.references("author_id", "authors").foreign_key(true);
                t.check_constraint("some_pages", "pages > 0");
            });
            s.add_column("books", "pages", |c| _ = c.integer().null());
            s.add_check_constraint("books", "some_pages_of_it", "pages > 0");
        })
        .await
        .unwrap();
        up(&db, 2, |s| {
            s.rename_index("books", "index_books_on_title_and_author_id", "both");
            s.remove_check_constraint("films", "some_pages", "pages > 0");
            s.remove_foreign_key("films", "authors");
            let named = |columns: &[&str], name: &'static str| {
                s.index_exists_with("books", columns.to_vec(), move |i| i.name == name)
            };
            let mut seen = vec![
                ("renamed", named(&["title", "author_id"], "both")),
                ("not another", named(&["title"], "index_books_on_title")),
            ];
            s.change_table("books", |t| {
                seen.push(("its check", t.check_constraint_exists("some_pages_of_it")));
                seen.push(("its key", t.foreign_key_exists("authors")));
            });
            s.change_table("films", |t| {
                seen.push(("no check", !t.check_constraint_exists("some_pages")));
                seen.push(("no key", !t.foreign_key_exists("authors")));
            });
            SEEN.set(seen);
        })
        .await
        .unwrap();
        assert_eq!(wrong(), [""; 0], "{:?}", db.dialect());
    }
}

/// `s.column_exists` and `s.index_exists` count what the migration did above.
#[tokio::test]
async fn a_migration_knows_what_it_did() {
    for db in dbs("own_mg_schema_state").await {
        up(&db, 1, library).await.unwrap();
        up(&db, 2, |s| {
            let mut seen = vec![
                ("title", s.column_exists("books", "title")),
                ("no pages", !s.column_exists("books", "pages")),
                ("no table", !s.column_exists("shops", "id")),
                ("title index", s.index_exists("books", "title")),
                ("no id index", !s.index_exists("books", "id")),
            ];
            s.add_column("books", "pages", |c| {
                c.integer().null().index();
            });
            s.remove_index("books", "title");
            s.create_table("shops", |t| {
                t.id();
            });
            seen.push(("pages", s.column_exists("books", "pages")));
            seen.push(("pages index", s.index_exists("books", "pages")));
            seen.push(("title index gone", !s.index_exists("books", "title")));
            seen.push(("shops", s.column_exists("shops", "id")));
            SEEN.set(seen);
        })
        .await
        .unwrap();
        assert_eq!(wrong(), [""; 0], "{:?}", db.dialect());
    }
}

/// A name that says its schema is the same table as the one on the search path.
#[tokio::test]
async fn a_key_is_found_whatever_way_its_table_is_named() {
    let Some(db) = pg("own_mg_named_key").await else {
        return;
    };
    up(&db, 1, library).await.unwrap();
    up(&db, 2, |s| {
        s.change_table("books", |t| {
            SEEN.set(vec![
                ("plain", t.foreign_key_exists("authors")),
                ("not another", !t.foreign_key_exists("books")),
            ]);
        });
    })
    .await
    .unwrap();
    assert_eq!(wrong(), [""; 0]);
    down(&db, 1, library).await.unwrap_err();
}

/// A key added in the block and removed again by its name is not there.
#[tokio::test]
async fn a_key_removed_by_its_name_is_gone() {
    thread_local!(static THERE: std::cell::RefCell<Vec<bool>> = const { std::cell::RefCell::new(Vec::new()) });
    let db = sqlite().await;
    up(&db, 1, |s| {
        s.create_table("authors", |t| _ = t.id());
        s.create_table("books", |t| _ = t.bigint("author_id"));
    })
    .await
    .unwrap();
    up(&db, 2, |s| {
        s.change_table("books", |t| {
            let mut seen = vec![t.foreign_key_exists("authors")];
            t.foreign_key("authors").name("by_author");
            seen.push(t.foreign_key_exists("authors"));
            // Not on this column, so not this key.
            t.remove_foreign_key("authors")
                .name("by_author")
                .column("other_id");
            seen.push(t.foreign_key_exists("authors"));
            t.remove_foreign_key("authors").name("by_author");
            seen.push(t.foreign_key_exists("authors"));
            t.references("editor_id", "authors").foreign_key(true);
            seen.push(t.foreign_key_exists("authors"));
            t.remove_reference("editor_id", "authors");
            seen.push(t.foreign_key_exists("authors"));
            THERE.set(seen);
        });
    })
    .await
    .ok();
    assert_eq!(THERE.take(), [false, true, true, false, true, false]);
}

/// Rails' `index_exists?` and `foreign_key_exists?` with options: inside a migration and of the live schema.
#[tokio::test]
async fn an_index_or_a_key_is_asked_for_with_options() {
    SEEN.take();
    for db in &dbs("with_options").await {
        up(db, 1, library).await.unwrap();
        up(db, 2, |s: &mut Schema| {
            s.change_table("books", |t| {
                let before = !t.index_exists_with("title", |i| i.unique);
                t.remove_index("title");
                t.index("title").unique();
                let after = t.index_exists_with("title", |i| i.unique);
                SEEN.with_borrow_mut(|seen| *seen = vec![("before", before), ("after", after)]);
            });
            let outside = s.index_exists_with("books", "title", |i| i.unique)
                && !s.index_exists_with("books", ["title", "author_id"], |i| i.unique);
            SEEN.with_borrow_mut(|seen| seen.push(("outside", outside)));
        })
        .await
        .unwrap();
        assert_eq!(wrong(), [""; 0]);

        let schema = db.schema();
        let index = |columns: &'static [&'static str], unique| {
            schema.index_exists_with("books", columns, move |i| i.unique == unique)
        };
        assert!(index(&["title"], true).await.unwrap());
        assert!(!index(&["title"], false).await.unwrap());
        assert!(!index(&["id"], false).await.unwrap());
        // No columns: any index of the table.
        assert!(index(&[], false).await.unwrap());
        let key = |to: &'static str, column: &'static str| {
            schema.foreign_key_exists_with("books", move |k| {
                k.to_table == to && k.primary_keys == [column]
            })
        };
        assert!(key("authors", "id").await.unwrap());
        assert!(!key("authors", "name").await.unwrap());
        assert!(!key("books", "id").await.unwrap());
    }
}

/// `remove_foreign_key table, column: ..`: the key on a column, with no word about the table it points at.
#[tokio::test]
async fn a_foreign_key_goes_by_its_column() {
    for db in dbs("own_mg_key_on").await {
        up(&db, 1, library).await.unwrap();
        up(&db, 2, |s| s.validate_foreign_key_on("books", "author_id"))
            .await
            .unwrap();
        let other = up(&db, 3, |s| {
            s.remove_foreign_key_on("books", "title");
        })
        .await;
        let message = other.unwrap_err().to_string();
        assert!(
            message.contains("Table 'books' has no foreign key for column: title"),
            "{message}"
        );
        assert_eq!(books(&db).await.2, 1);
        let gone = |s: &mut Schema| {
            s.change_table("books", |t| {
                t.remove_foreign_key_on("author_id");
                assert!(!t.foreign_key_exists_on("author_id"));
            });
        };
        up(&db, 3, gone).await.unwrap();
        assert_eq!(books(&db).await.2, 0);
        // Rails: "remove_foreign_key is only reversible if given a second table".
        let back = down(&db, 3, gone).await;
        assert!(
            matches!(back, Err(loco_orm::Error::Irreversible { .. })),
            "{back:?}"
        );
        up(&db, 4, |s| {
            s.remove_foreign_key_on("books", "author_id").if_exists();
        })
        .await
        .unwrap();
    }
}

/// A key removed by its name or its column names no other table, so a table prefix has nothing to add to.
#[tokio::test]
async fn a_foreign_key_goes_by_name_or_column_under_a_table_prefix() {
    let run = async |db: &Db, version, change: fn(&mut Schema)| {
        let one = Migrations::new()
            .table_names(&TableNames::new("p_", "_s"))
            .add(version, "change", F(change));
        Migrator::new(db, one).up().await.unwrap();
        db.schema().foreign_keys("p_books_s").await.unwrap().len()
    };
    for db in dbs("own_mg_key_prefix").await {
        assert_eq!(run(&db, 1, library).await, 1);
        let by_column = |s: &mut Schema| {
            s.remove_foreign_key_on("books", "author_id");
        };
        assert_eq!(run(&db, 2, by_column).await, 0);
        let named = |s: &mut Schema| {
            s.add_foreign_key("books", "authors").name("by_author");
        };
        assert_eq!(run(&db, 3, named).await, 1);
        let by_name = |s: &mut Schema| {
            s.remove_foreign_key_named("books", "by_author");
        };
        assert_eq!(run(&db, 4, by_name).await, 0);
    }
}
