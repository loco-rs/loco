//! What a removal takes: only the key, index or constraint that has every option it was given.
use std::cell::Cell;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::reflect::{DbAction, DbDefault};
use loco_orm::raw;
use loco_orm::{Db, Error, Reflect};

use super::common::{dbs, pg, F};
use super::{down, run, up};

type Change = fn(&mut Schema);

/// The names of the table's foreign keys, sorted.
async fn keys(db: &Db, table: &str) -> Vec<String> {
    let keys = db.schema().foreign_keys(table).await.unwrap();
    let mut names: Vec<_> = keys.into_iter().filter_map(|k| k.name).collect();
    names.sort();
    names
}

async fn indexes(db: &Db, table: &str) -> Vec<String> {
    let indexes = db.schema().indexes(table).await.unwrap();
    let mut names: Vec<_> = indexes.into_iter().map(|i| i.name).collect();
    names.sort();
    names
}

async fn uniques(db: &Db, table: &str) -> Vec<String> {
    let found = db.schema().unique_constraints(table).await.unwrap();
    let mut names: Vec<_> = found.into_iter().map(|u| u.name).collect();
    names.sort();
    names
}

/// `change` fails as Rails' `ArgumentError` does.
#[track_caller]
fn refused<T: std::fmt::Debug>(result: loco_orm::Result<T>, says: &str) {
    match result {
        Err(Error::Configuration(message)) if message.contains(says) => {}
        other => panic!("expected `{says}`, got {other:?}"),
    }
}

const ONE: &str = "fk_rails_78146ddd2e";

/// Two keys on one column.
fn astronauts(s: &mut Schema) {
    s.create_table("rockets", |t| {
        t.id();
        t.bigint("code");
        t.unique(["code"]);
    });
    s.create_table("astronauts", |t| {
        t.id();
        t.bigint("rocket_id").null();
        t.bigint("spare_id").null();
        t.foreign_key("rockets");
        t.foreign_key("rockets").name("custom_pk");
    });
}

#[tokio::test]
async fn a_foreign_key_is_removed_by_its_name() {
    for db in dbs("own_rm_fk_name").await {
        up(&db, 1, astronauts).await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, ["custom_pk", ONE]);
        let named: Change = |s| {
            s.remove_foreign_key("astronauts", "rockets")
                .name("custom_pk");
        };
        up(&db, 2, named).await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, [ONE], "{:?}", db.dialect());
        down(&db, 2, named).await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, ["custom_pk", ONE]);
        refused(
            up(&db, 3, |s| {
                s.remove_foreign_key("astronauts", "rockets").name("other");
            })
            .await,
            "has no foreign key for rockets",
        );
        assert_eq!(keys(&db, "astronauts").await, ["custom_pk", ONE]);
    }
}

/// The later migration rebuilds the table on SQLite from what the earlier ones made.
#[tokio::test]
async fn a_later_migration_knows_which_key_was_removed() {
    for db in dbs("own_rm_fk_later").await {
        let all = || {
            Migrations::new()
                .add(1, "one", super::F(astronauts))
                .add(
                    2,
                    "two",
                    super::F(|s: &mut Schema| {
                        s.remove_foreign_key("astronauts", "rockets")
                            .name("custom_pk");
                    }),
                )
                .add(
                    3,
                    "three",
                    super::F(|s: &mut Schema| {
                        s.change_column_null("astronauts", "spare_id", false);
                    }),
                )
        };
        Migrator::new(&db, all()).up().await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, [ONE], "{:?}", db.dialect());
        Migrator::new(&db, all()).down(2).await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, ["custom_pk", ONE]);
    }
}

#[tokio::test]
async fn a_foreign_key_with_other_options_stays() {
    for db in dbs("own_rm_fk_options").await {
        up(&db, 1, |s| {
            s.create_table("rockets", |t| {
                t.id();
            });
            s.create_table("astronauts", |t| {
                t.id();
                t.bigint("rocket_id").null();
                t.foreign_key("rockets").on_delete(OnDelete::Restrict);
            });
        })
        .await
        .unwrap();
        let wrong: [Change; 6] = [
            |s| {
                s.remove_foreign_key("astronauts", "rockets")
                    .on_delete(OnDelete::Cascade);
            },
            |s| {
                s.remove_foreign_key("astronauts", "rockets")
                    .on_update(OnDelete::Cascade);
            },
            |s| {
                s.remove_foreign_key("astronauts", "rockets").deferrable();
            },
            |s| {
                s.remove_foreign_key("astronauts", "rockets")
                    .primary_key("code");
            },
            // `if_exists` asks for a key on the column alone, as in Rails.
            |s| {
                s.remove_foreign_key("astronauts", "rockets")
                    .on_delete(OnDelete::Cascade)
                    .if_exists();
            },
            |s| {
                s.change_table("astronauts", |t| {
                    t.remove_foreign_key("rockets").on_delete(OnDelete::Cascade);
                });
            },
        ];
        for (n, wrong) in wrong.into_iter().enumerate() {
            let version = 10 + i64::try_from(n).unwrap();
            refused(up(&db, version, wrong).await, "has no foreign key");
            assert_eq!(keys(&db, "astronauts").await, [ONE], "{:?}", db.dialect());
        }
        let right: Change = |s| {
            s.remove_foreign_key("astronauts", "rockets")
                .on_delete(OnDelete::Restrict)
                .primary_key("id");
        };
        up(&db, 2, right).await.unwrap();
        assert!(keys(&db, "astronauts").await.is_empty());
    }
}

/// The default name says nothing of the table a key points at.
#[tokio::test]
async fn a_key_on_the_column_to_another_table_stays() {
    for db in dbs("own_rm_fk_table").await {
        up(&db, 1, |s| {
            for name in ["people", "humans"] {
                s.create_table(name, |t| {
                    t.id();
                });
            }
            s.create_table("dogs", |t| {
                t.id();
                t.bigint("person_id").null();
                t.foreign_key("humans").column("person_id");
            });
        })
        .await
        .unwrap();
        let before = keys(&db, "dogs").await;
        refused(
            up(&db, 2, |s| {
                s.remove_foreign_key("dogs", "people");
            })
            .await,
            "has no foreign key for people",
        );
        up(&db, 3, |s| {
            s.remove_foreign_key("dogs", "people").if_exists();
        })
        .await
        .unwrap();
        assert_eq!(keys(&db, "dogs").await, before, "{:?}", db.dialect());
    }
}

/// Reverting an `add_foreign_key` removes the key it made, not the other one on the column.
#[tokio::test]
async fn an_added_key_is_the_one_reverted() {
    for db in dbs("own_rm_fk_revert").await {
        up(&db, 1, |s| {
            s.create_table("rockets", |t| {
                t.id();
            });
            s.create_table("astronauts", |t| {
                t.id();
                t.bigint("rocket_id").null();
                t.foreign_key("rockets").name("custom_pk");
            });
        })
        .await
        .unwrap();
        let plain: Change = |s| {
            s.add_foreign_key("astronauts", "rockets");
        };
        up(&db, 2, plain).await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, ["custom_pk", ONE]);
        down(&db, 2, plain).await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, ["custom_pk"]);
    }
}

/// A table `execute()` made: the removal reads what it has.
#[tokio::test]
async fn a_table_the_migrations_did_not_make_is_read() {
    for db in dbs("own_rm_unknown").await {
        run(&db, "CREATE TABLE rockets (id bigint PRIMARY KEY)").await;
        run(
            &db,
            "CREATE TABLE astronauts (id bigint PRIMARY KEY, rocket_id bigint, \
             CONSTRAINT fk_rails_78146ddd2e FOREIGN KEY (rocket_id) REFERENCES rockets (id) \
             ON DELETE RESTRICT, \
             CONSTRAINT custom_pk FOREIGN KEY (rocket_id) REFERENCES rockets (id), \
             CONSTRAINT positive CHECK (rocket_id > 0))",
        )
        .await;
        run(&db, "CREATE INDEX by_rocket ON astronauts (rocket_id)").await;
        let wrong: [(Change, &str); 5] = [
            (
                |s| {
                    s.remove_foreign_key("astronauts", "rockets").name("other");
                },
                "has no foreign key",
            ),
            (
                |s| {
                    s.remove_foreign_key("astronauts", "rockets")
                        .on_delete(OnDelete::Cascade);
                },
                "has no foreign key",
            ),
            (
                |s| {
                    s.remove_check_constraint("astronauts", "custom_pk", "rocket_id > 0");
                },
                "has no check constraint",
            ),
            (
                |s| {
                    s.remove_index("astronauts", "rocket_id").unique();
                },
                "No indexes found",
            ),
            (
                |s| {
                    s.remove_index("astronauts", "id").name("by_rocket");
                },
                "No indexes found",
            ),
        ];
        for (n, (wrong, says)) in wrong.into_iter().enumerate() {
            let version = 10 + i64::try_from(n).unwrap();
            refused(up(&db, version, wrong).await, says);
        }
        assert_eq!(keys(&db, "astronauts").await, ["custom_pk", ONE]);
        up(&db, 2, |s| {
            s.remove_foreign_key("astronauts", "rockets")
                .name("custom_pk");
            s.remove_index("astronauts", "rocket_id");
        })
        .await
        .unwrap();
        assert_eq!(keys(&db, "astronauts").await, [ONE], "{:?}", db.dialect());
        assert!(indexes(&db, "astronauts").await.is_empty());
    }
}

/// An index the migrations made and somebody renamed since is found by its columns, in a bulk change too.
#[tokio::test]
async fn a_bulk_change_finds_an_index_renamed_by_hand() {
    for db in dbs("own_rm_bulk_index").await {
        let made: Change = |s| {
            astronauts(s);
            s.add_index("astronauts", "rocket_id");
        };
        let removed: Change = |s| {
            s.change_table_bulk("astronauts", |t| {
                t.text("name").null();
                t.remove_index("rocket_id");
            });
        };
        up(&db, 1, made).await.unwrap();
        run(&db, "DROP INDEX index_astronauts_on_rocket_id").await;
        run(&db, "CREATE INDEX odd ON astronauts (rocket_id)").await;
        let both = Migrations::new().add(1, "change", F(made));
        let both = both.add(2, "change", F(removed));
        Migrator::new(&db, both).up().await.unwrap();
        assert!(indexes(&db, "astronauts").await.is_empty());
        assert!(db
            .schema()
            .column_exists("astronauts", "name")
            .await
            .unwrap());
    }
}

#[tokio::test]
async fn a_key_is_validated_by_what_it_was_given() {
    let Some(db) = pg("own_rm_fk_validate").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("rockets", |t| {
            t.id();
        });
        s.create_table("astronauts", |t| {
            t.id();
            t.bigint("rocket_id").null();
        });
        s.add_foreign_key("astronauts", "rockets").validate(false);
        s.add_foreign_key("astronauts", "rockets")
            .validate(false)
            .name("custom_pk");
    })
    .await
    .unwrap();
    up(&db, 2, |s| {
        s.validate_foreign_key("astronauts", "rockets")
            .name("custom_pk");
    })
    .await
    .unwrap();
    let valid: Vec<_> = db.schema().foreign_keys("astronauts").await.unwrap();
    let valid: Vec<_> = valid.iter().filter(|k| k.validated).collect();
    assert_eq!(valid.len(), 1);
    assert_eq!(valid[0].name.as_deref(), Some("custom_pk"));
    refused(
        up(&db, 3, |s| {
            s.validate_foreign_key("astronauts", "rockets")
                .on_delete(OnDelete::Cascade);
        })
        .await,
        "has no foreign key",
    );
    // `validate(false)` means the key that is not valid.
    up(&db, 4, |s| {
        s.remove_foreign_key("astronauts", "rockets")
            .validate(false);
    })
    .await
    .unwrap();
    assert_eq!(keys(&db, "astronauts").await, ["custom_pk"]);
}

fn posts(s: &mut Schema) {
    s.create_table("posts", |t| {
        t.id();
        t.string("a");
        t.string("b");
        t.index("a").name("plain_a");
        t.index("a").unique().name("unique_a");
        t.index("b").name("only_b");
    });
}

#[tokio::test]
async fn an_index_is_removed_by_everything_it_was_given() {
    for db in dbs("own_rm_index").await {
        up(&db, 1, posts).await.unwrap();
        let wrong: [(Change, &str); 4] = [
            (
                |s| {
                    s.remove_index("posts", "a");
                },
                "Multiple indexes found on posts columns",
            ),
            (
                |s| {
                    s.remove_index("posts", "b").name("plain_a");
                },
                "No indexes found",
            ),
            (
                |s| {
                    s.remove_index("posts", "b").unique();
                },
                "No indexes found",
            ),
            (
                |s| {
                    s.remove_index("posts", "a").name("index_posts_on_a");
                },
                "No indexes found",
            ),
        ];
        for (n, (wrong, says)) in wrong.into_iter().enumerate() {
            let version = 10 + i64::try_from(n).unwrap();
            refused(up(&db, version, wrong).await, says);
        }
        // The index on the columns, whatever its name.
        up(&db, 2, |s| {
            s.remove_index("posts", "b");
            s.remove_index("posts", "a").unique();
        })
        .await
        .unwrap();
        assert_eq!(
            indexes(&db, "posts").await,
            ["plain_a"],
            "{:?}",
            db.dialect()
        );
    }
}

/// Reverting an `add_index` removes the index it made.
#[tokio::test]
async fn an_added_index_is_the_one_reverted() {
    for db in dbs("own_rm_index_revert").await {
        up(&db, 1, posts).await.unwrap();
        let plain: Change = |s| {
            s.add_index("posts", "b");
        };
        up(&db, 2, plain).await.unwrap();
        assert_eq!(indexes(&db, "posts").await.len(), 4);
        down(&db, 2, plain).await.unwrap();
        assert_eq!(
            indexes(&db, "posts").await,
            ["only_b", "plain_a", "unique_a"]
        );
    }
}

#[tokio::test]
async fn a_unique_constraint_is_removed_by_everything_it_was_given() {
    let Some(db) = pg("own_rm_unique").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("slots", |t| {
            t.id();
            t.integer("a");
            t.integer("b");
            t.index("b").unique().name("by_b");
        });
        s.add_unique_constraint("slots", "a").name("plain");
        s.add_unique_constraint("slots", "a")
            .name("late")
            .deferrable();
        s.add_unique_constraint_using_index("slots", "by_b")
            .name("promoted");
    })
    .await
    .unwrap();
    let wrong: [Change; 3] = [
        |s| {
            s.remove_unique_constraint("slots", "b").name("plain");
        },
        |s| {
            s.remove_unique_constraint("slots", "a")
                .name("plain")
                .deferrable();
        },
        |s| {
            s.remove_unique_constraint("slots", "a")
                .deferrable_immediate();
        },
    ];
    for (n, wrong) in wrong.into_iter().enumerate() {
        let version = 10 + i64::try_from(n).unwrap();
        refused(up(&db, version, wrong).await, "has no unique constraint");
    }
    up(&db, 2, |s| {
        s.remove_unique_constraint("slots", "a").deferrable();
        s.remove_unique_constraint("slots", "b");
    })
    .await
    .unwrap();
    assert_eq!(uniques(&db, "slots").await, ["plain"]);
}

/// A constraint found by its expression has the rest of the definition too.
#[tokio::test]
async fn an_exclusion_constraint_with_other_options_stays() {
    let Some(db) = pg("own_rm_exclusion").await else {
        return;
    };
    let spans: Change = |s| {
        s.create_table("spans", |t| {
            t.id();
            t.integer("a");
        });
        s.add_exclusion_constraint("spans", "int4range(a, a, '[]') WITH &&")
            .using("gist")
            .where_("a > 0")
            .name("mine");
    };
    let with = |version, change: Change| {
        let all = Migrations::new().add(1, "spans", super::F(spans));
        Migrator::new(&db, all.add(version, "change", super::F(change)))
    };
    refused(
        with(2, |s| {
            s.remove_exclusion_constraint("spans", "int4range(a, a, '[]') WITH &&")
                .where_("a > 1");
        })
        .up()
        .await,
        "has no exclusion constraint",
    );
    with(3, |s| {
        s.remove_exclusion_constraint("spans", "int4range(a, a, '[]') WITH &&")
            .where_("a > 0");
    })
    .up()
    .await
    .unwrap();
    let left = db.schema().exclusion_constraints("spans").await.unwrap();
    assert!(left.is_empty(), "{left:?}");
}

thread_local! {
    static STAYS: Cell<bool> = const { Cell::new(false) };
}

/// `foreign_key_exists` after a removal in the same block.
#[tokio::test]
async fn change_table_forgets_the_named_key_only() {
    for db in dbs("own_rm_probe").await {
        up(&db, 1, |s| {
            s.create_table("rockets", |t| {
                t.id();
            });
            s.create_table("astronauts", |t| {
                t.id();
                t.bigint("rocket_id").null();
                t.bigint("spare_id").null();
                t.foreign_key("rockets");
                t.foreign_key("rockets").column("spare_id").name("spare");
            });
        })
        .await
        .unwrap();
        up(&db, 2, |s| {
            s.change_table("astronauts", |t| {
                t.remove_foreign_key("rockets").name("spare");
                STAYS.set(t.foreign_key_exists_on("rocket_id"));
            });
        })
        .await
        .unwrap();
        assert!(STAYS.get(), "{:?}", db.dialect());
        assert_eq!(keys(&db, "astronauts").await, [ONE]);
    }
}

/// `add_foreign_key(.., if_not_exists: true)` asks for the columns, the table and the key given.
#[tokio::test]
async fn a_key_there_under_another_primary_key_is_the_same_key() {
    for db in dbs("own_rm_if_not").await {
        up(&db, 1, astronauts).await.unwrap();
        up(&db, 2, |s| {
            s.add_foreign_key("astronauts", "rockets")
                .column("spare_id")
                .primary_key("code");
            s.add_foreign_key("astronauts", "rockets")
                .column("spare_id")
                .name("again")
                .if_not_exists();
        })
        .await
        .unwrap();
        let names = keys(&db, "astronauts").await;
        assert_eq!(names.len(), 3, "{:?}: {names:?}", db.dialect());
        let left = raw::query::<(i64,)>("SELECT count(*) FROM astronauts");
        assert_eq!(left.one().on(&db).await.unwrap().0, 0);
    }
}

/// Two keys on one column: each has its own name and actions, in SQLite too.
#[tokio::test]
async fn keys_on_one_column_are_told_apart() {
    for db in dbs("own_rm_two_keys").await {
        run(&db, "CREATE TABLE p (id bigint PRIMARY KEY)").await;
        run(
            &db,
            "CREATE TABLE c (a bigint REFERENCES p (id) ON DELETE SET NULL, b bigint, \
             CONSTRAINT one FOREIGN KEY (a) REFERENCES p (id) ON DELETE CASCADE, \
             CONSTRAINT other FOREIGN KEY (b) REFERENCES p (id), \
             CONSTRAINT two FOREIGN KEY (a) REFERENCES p (id) ON DELETE RESTRICT \
             DEFERRABLE INITIALLY DEFERRED)",
        )
        .await;
        let mut seen: Vec<_> = db.schema().foreign_keys("c").await.unwrap();
        seen.retain(|k| k.name.as_deref() != Some("c_a_fkey") && k.name.is_some());
        seen.sort_by(|a, b| a.name.cmp(&b.name));
        let seen: Vec<_> = seen
            .iter()
            .map(|k| {
                let name = k.name.as_deref().unwrap();
                (name, k.on_delete, k.initially_deferred)
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("one", DbAction::Cascade, false),
                ("other", DbAction::NoAction, false),
                ("two", DbAction::Restrict, true)
            ],
            "{:?}",
            db.dialect()
        );
    }
}

/// A default is a literal when it is one quoted text; `'a' || 'b'` is an expression.
#[tokio::test]
async fn a_default_made_of_texts_is_an_expression() {
    for db in dbs("own_mg_defaults").await {
        run(
            &db,
            "CREATE TABLE made (a text DEFAULT ('Ruby ' || 'on ' || 'Rails'), \
             b text DEFAULT 'it''s | ''so''', c text DEFAULT '', d text DEFAULT '''')",
        )
        .await;
        let columns = db.schema().columns("made").await.unwrap();
        let literal = |text: &str| Some(DbDefault::Literal(text.to_owned()));
        assert!(
            matches!(&columns[0].default, Some(DbDefault::Expression(sql)) if sql.contains("||")),
            "{:?}",
            columns[0].default
        );
        assert_eq!(columns[1].default, literal("it's | 'so'"));
        assert_eq!(columns[2].default, literal(""));
        assert_eq!(columns[3].default, literal("'"));
    }
}

/// `change` runs as one more migration after `first`.
fn after<'d>(db: &'d Db, first: Change, change: Change) -> Migrator<'d> {
    let all = Migrations::new().add(1, "first", super::F(first));
    Migrator::new(db, all.add(2, "then", super::F(change)))
}

/// Whether the last migration has no way back.
async fn one_way(migrator: &Migrator<'_>) -> bool {
    matches!(
        migrator.down(1).await.unwrap_err(),
        Error::Irreversible { .. }
    )
}

/// Rails `remove_foreign_key :a, name: ".."`, `remove_index :a, name: ".."`.
#[tokio::test]
async fn a_name_alone_says_what_to_remove() {
    let first: Change = |s| {
        astronauts(s);
        posts(s);
    };
    for db in dbs("own_rm_named").await {
        let at = db.dialect();
        let changes: [Change; 2] = [
            |s| {
                s.remove_foreign_key_named("astronauts", "custom_pk");
                s.remove_index_named("posts", "plain_a");
                s.remove_index_named("posts", "gone").if_exists();
                s.remove_foreign_key_named("astronauts", "gone").if_exists();
            },
            |s| {
                s.change_table("astronauts", |t| {
                    t.remove_foreign_key_named("custom_pk");
                });
                s.change_table("posts", |t| {
                    t.remove_index_named("plain_a");
                });
            },
        ];
        for change in changes {
            let migrator = after(&db, first, change);
            migrator.up().await.unwrap();
            assert_eq!(keys(&db, "astronauts").await, [ONE], "{at:?}");
            assert_eq!(indexes(&db, "posts").await, ["only_b", "unique_a"]);
            assert!(one_way(&migrator).await);
            for table in ["astronauts", "rockets", "posts", "schema_migrations"] {
                run(&db, &format!("DROP TABLE {table}")).await;
            }
        }
        let missing: Change = |s| {
            s.remove_foreign_key_named("astronauts", "gone");
        };
        refused(after(&db, first, missing).up().await, "no foreign key");
        // Rails compares the names the columns give.
        up(&db, 7, |s| {
            s.add_index("posts", ["a", "b"]).name("both");
            s.remove_index("posts", "a_and_b");
        })
        .await
        .unwrap();
        assert_eq!(indexes(&db, "posts").await.len(), 3);
    }
}

/// Rails `remove_constraint :a, ".."`: one of any kind.
#[tokio::test]
async fn a_constraint_of_any_kind_is_removed_by_its_name() {
    let first: Change = |s| {
        astronauts(s);
        s.add_check_constraint("astronauts", "positive", "rocket_id > 0");
    };
    let both: Change = |s| {
        s.remove_constraint("astronauts", "custom_pk");
        s.remove_constraint("astronauts", "positive");
    };
    for db in dbs("own_rm_constraint").await {
        let at = db.dialect();
        let migrator = after(&db, first, both);
        migrator.up().await.unwrap();
        assert_eq!(keys(&db, "astronauts").await, [ONE], "{at:?}");
        let checks = db.schema().check_constraints("astronauts").await.unwrap();
        assert!(checks.is_empty(), "{checks:?}");
        assert!(one_way(&migrator).await);
        // A table the migrations did not make, and a name it does not have.
        up(&db, 8, |s| {
            s.remove_constraint("astronauts", "fk_rails_78146ddd2e");
        })
        .await
        .unwrap();
        assert!(keys(&db, "astronauts").await.is_empty(), "{at:?}");
        let gone = up(&db, 9, |s| s.remove_constraint("astronauts", "gone")).await;
        assert!(gone.is_err(), "{at:?}");
    }
}

#[tokio::test]
async fn a_unique_constraint_is_removed_by_its_name() {
    let Some(db) = pg("own_rm_constraint_pg").await else {
        return;
    };
    let first: Change = |s| {
        s.create_table("slots", |t| {
            t.id();
            t.integer("a");
        });
        s.add_unique_constraint("slots", "a").name("one_a");
        s.add_exclusion_constraint("slots", "int4range(a, a, '[]') WITH &&")
            .using("gist")
            .name("apart");
    };
    let all: Change = |s| {
        s.remove_constraint("slots", "one_a");
        s.remove_constraint("slots", "apart");
        s.remove_constraint("slots", "slots_pkey");
    };
    after(&db, first, all).up().await.unwrap();
    assert!(uniques(&db, "slots").await.is_empty());
    assert!(db.schema().primary_key("slots").await.unwrap().is_empty());
}

/// Rails `t.remove :a, :b, type: :string, null: false`.
#[tokio::test]
async fn change_table_removes_several_columns() {
    let first: Change = |s| {
        s.create_table("posts", |t| {
            t.id();
            t.string("a");
            t.string("b");
        });
    };
    for db in dbs("own_rm_columns").await {
        let at = db.dialect();
        let both: Change = |s| {
            s.change_table("posts", |t| {
                t.remove_columns_with(["a", "b"], |c| {
                    c.string();
                });
                STAYS.set(!t.column_exists("a"));
            });
        };
        let migrator = after(&db, first, both);
        let names = async || {
            let columns = db.schema().columns("posts").await.unwrap();
            let named = columns.into_iter().map(|c| (c.name, c.null));
            named.collect::<Vec<_>>()
        };
        migrator.up().await.unwrap();
        assert!(STAYS.get(), "{at:?}");
        assert_eq!(names().await.len(), 1, "{at:?}");
        migrator.down(1).await.unwrap();
        let back = names().await;
        assert_eq!(back.len(), 3, "{at:?}");
        assert!(back.iter().all(|(_, null)| !null), "{at:?} {back:?}");
        let plain = after(&db, first, |s| {
            s.change_table("posts", |t| t.remove_columns(["a", "b"]));
        });
        plain.up().await.unwrap();
        assert_eq!(names().await.len(), 1, "{at:?}");
        assert!(one_way(&plain).await);
        let none: Change = |s| s.change_table("posts", |t| t.remove_columns(Vec::<String>::new()));
        refused(up(&db, 9, none).await, "at least one column name");
    }
}

/// Rails `t.foreign_key_exists?(name: ..)`.
#[tokio::test]
async fn change_table_finds_a_key_by_its_name() {
    thread_local!(static SEEN: Cell<[bool; 3]> = const { Cell::new([false; 3]) });
    for db in dbs("own_rm_key_name").await {
        up(&db, 1, astronauts).await.unwrap();
        up(&db, 2, |s| {
            s.change_table("astronauts", |t| {
                let there = t.foreign_key_name_exists("custom_pk");
                t.remove_foreign_key_named("custom_pk");
                let after = t.foreign_key_name_exists("custom_pk");
                SEEN.set([there, after, t.foreign_key_name_exists(ONE)]);
            });
        })
        .await
        .unwrap();
        assert_eq!(SEEN.get(), [true, false, true], "{:?}", db.dialect());
    }
}

/// A dot in a column's name is part of the name of its index, not a schema.
#[tokio::test]
async fn an_index_on_a_dotted_column_is_removed() {
    const NAME: &str = "index_dots_on_a.b";
    for db in dbs("own_rm_dotted_index").await {
        let table: Change = |s| {
            s.create_table("dots", |t| {
                t.id();
                t.string("a.b").null();
            });
        };
        up(&db, 1, table).await.unwrap();
        let add: Change = |s| {
            s.add_index("dots", ["a.b"]).comment("dotted");
        };
        up(&db, 2, add).await.unwrap();
        assert_eq!(indexes(&db, "dots").await, [NAME]);
        down(&db, 2, add).await.unwrap();
        assert!(indexes(&db, "dots").await.is_empty(), "{:?}", db.dialect());

        let removals: [Change; 2] = [
            |s| {
                s.remove_index("dots", "a.b");
            },
            |s| {
                s.remove_index("dots", "a.b").name(NAME);
            },
        ];
        for (at, remove) in (0..).zip(removals) {
            up(&db, 3 + at * 2, add).await.unwrap();
            up(&db, 4 + at * 2, remove).await.unwrap();
            assert!(indexes(&db, "dots").await.is_empty(), "{:?}", db.dialect());
        }
        up(&db, 7, add).await.unwrap();
        let rename: Change = |s| s.rename_index("dots", NAME, "plain");
        up(&db, 8, rename).await.unwrap();
        assert_eq!(indexes(&db, "dots").await, ["plain"]);
        down(&db, 8, rename).await.unwrap();
        assert_eq!(indexes(&db, "dots").await, [NAME]);
    }
}
