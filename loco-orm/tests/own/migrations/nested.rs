//! What a migration's settings and probes are inside its blocks, and what older releases made of the same calls. The
//! types and names are the ones ActiveRecord 8.1 gives.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::DatetimeType::Timestamptz;
use loco_orm::{raw, Error, Reflect};

use super::common::{dbs, sqlite, F};
use super::run;

/// The statements of `call` in `direction`, after a table `posts (id, title, n)`.
async fn plan_in(
    dialect: Dialect,
    direction: Direction,
    call: fn(&mut Schema),
) -> loco_orm::Result<String> {
    let db = sqlite().await;
    let base = F(|s: &mut Schema| {
        s.create_table("posts", |t| {
            t.id();
            t.string("title");
            t.text("n").null();
        });
    });
    let all = Migrations::new()
        .add(1, "base", base)
        .add(2, "call", F(call));
    let plan = Migrator::new(&db, all).plan(direction, dialect)?;
    let from = plan.iter().position(|l| l.starts_with("-- 2 ")).unwrap();
    let lines = plan[from + 1..]
        .iter()
        .take_while(|l| !l.starts_with("-- 1 "));
    Ok(lines.map(String::as_str).collect::<Vec<_>>().join(";\n"))
}

async fn pg(call: fn(&mut Schema)) -> String {
    plan_in(Dialect::Postgres, Direction::Up, call)
        .await
        .unwrap()
}

#[tokio::test]
async fn added_timestamps_have_the_type_of_a_new_tables() {
    let plan = pg(|s| s.add_timestamps("posts")).await;
    assert!(
        plan.contains(r#""created_at" timestamp(6) NOT NULL"#),
        "{plan}"
    );
    let plan = pg(|s| {
        s.datetime_type(Timestamptz);
        s.add_timestamps("posts");
    })
    .await;
    assert!(
        plan.contains(r#""created_at" timestamp(6) with time zone NOT NULL"#),
        "{plan}"
    );
    for (level, ty) in [
        (Compat::V6_1, r#""updated_at" timestamp(6) NOT NULL"#),
        (Compat::V5_2, r#""updated_at" timestamp NOT NULL"#),
    ] {
        LEVEL.set(level);
        let plan = pg(|s| {
            s.compat(LEVEL.get());
            s.add_timestamps("posts");
        })
        .await;
        assert!(plan.contains(ty), "{level:?}: {plan}");
    }
}

thread_local! {
    static LEVEL: std::cell::Cell<Compat> = const { std::cell::Cell::new(Compat::Current) };
}

/// `datetime_type` holds for every `datetime` the migration writes, in its blocks too.
#[tokio::test]
async fn datetime_type_holds_everywhere_in_the_migration() {
    type Call = (&'static str, fn(&mut Schema));
    let calls: [Call; 8] = [
        ("timestamps", |s| {
            s.create_table("k", |t| {
                t.timestamps();
            });
        }),
        ("soft_delete", |s| {
            s.create_table("k", |t| {
                t.soft_delete();
            });
        }),
        ("change_column", |s| {
            s.change_column("posts", "n", |c| {
                c.datetime();
            });
        }),
        ("change", |s| {
            s.change_table("posts", |t| {
                t.change("n", |c| {
                    c.datetime();
                });
            });
        }),
        ("on", |s| {
            s.on(Dialect::Postgres, |s| {
                s.add_column("posts", "at", |c| {
                    c.datetime();
                });
            });
        }),
        ("up_only", |s| {
            s.up_only(|s| {
                s.add_column("posts", "at", |c| {
                    c.datetime();
                });
            });
        }),
        ("reversible", |s| {
            s.reversible(|dir| {
                dir.up(|s| {
                    s.add_column("posts", "at", |c| {
                        c.datetime();
                    });
                });
            });
        }),
        ("join table", |s| {
            s.create_join_table("posts", "tags", |t| {
                t.datetime("at");
            });
        }),
    ];
    for (name, call) in calls {
        CALL.set(call);
        let plan = pg(|s| {
            s.datetime_type(Timestamptz);
            CALL.get()(s);
        })
        .await;
        assert!(
            plan.contains("timestamp(6) with time zone"),
            "{name}: {plan}"
        );
        assert_eq!(
            plan.matches("timestamp(6)").count(),
            plan.matches("with time zone").count(),
            "{name}: {plan}"
        );
    }
}

thread_local! {
    static CALL: std::cell::Cell<fn(&mut Schema)> = const { std::cell::Cell::new(|_| {}) };
}

#[tokio::test]
async fn a_reversible_block_keeps_the_level_of_its_migration() {
    let plan = pg(|s| {
        s.compat(Compat::V5_0);
        s.reversible(|dir| {
            dir.up(|s| {
                s.create_table("k", |t| {
                    t.id();
                    t.references("p_id", "posts");
                    t.timestamps();
                });
            });
        });
    })
    .await;
    assert!(
        plan.contains(
            r#""id" serial PRIMARY KEY, "p_id" integer NOT NULL, "created_at" timestamp NOT NULL"#
        ),
        "{plan}"
    );
}

/// Undone, a reference and the timestamps come back as their release made them.
#[tokio::test]
async fn what_a_block_removed_comes_back_as_its_release_made_it() {
    let down = |call| plan_in(Dialect::Postgres, Direction::Down, call);
    let plan = down(|s| {
        s.compat(Compat::V5_0);
        s.change_table("posts", |t| {
            t.remove_reference("p_id", "authors");
            t.remove_timestamps();
        });
    })
    .await
    .unwrap();
    assert!(plan.contains(r#""p_id" integer NOT NULL"#), "{plan}");
    assert!(
        plan.contains(r#""created_at" timestamp NOT NULL"#),
        "{plan}"
    );
    let plan = down(|s| {
        s.compat(Compat::V4_2);
        s.change_table("posts", |t| {
            t.remove_reference("p_id", "authors");
        });
        s.remove_reference("posts", "q_id", "authors");
    })
    .await
    .unwrap();
    assert!(!plan.contains("INDEX"), "{plan}");
}

/// A probe in a block sees what the migration did before the block.
#[tokio::test]
async fn a_probe_in_a_block_sees_what_came_before_it() {
    let plan = pg(|s| {
        fn ask(s: &mut Schema, from: &str) {
            if s.column_exists("fresh", "a") && s.index_exists("fresh", "a") {
                s.execute(from);
            }
        }
        s.create_table("fresh", |t| {
            t.id();
            t.string("a").index();
        });
        s.on(Dialect::Postgres, |s| ask(s, "in on"));
        s.up_only(|s| ask(s, "in up_only"));
        s.reversible(|dir| dir.up(|s| ask(s, "in reversible")));
        s.transaction(|s| s.up_only(|s| ask(s, "two deep")));
        s.up_only(|s| {
            s.change_table("fresh", |t| {
                if t.column_exists("a") {
                    t.string("b");
                }
            });
        });
    })
    .await;
    for from in [
        "in on",
        "in up_only",
        "in reversible",
        "two deep",
        r#"ADD COLUMN "b""#,
    ] {
        assert!(plan.contains(from), "{from}: {plan}");
    }
}

/// `t.index_exists` counts the index that comes with a column, and forgets one whose column is gone.
#[tokio::test]
async fn index_exists_counts_every_index_of_the_block() {
    let mut s = Schema::new();
    s.change_table("posts", |t| {
        t.morph("owner");
        t.string("slug").index();
        t.timestamps().index();
        assert!(t.index_exists(["owner_type", "owner_id"]));
        assert!(t.index_exists("slug"));
        assert!(t.index_exists("created_at") && t.index_exists("updated_at"));
        t.rename("slug", "name");
        assert!(t.index_exists("name") && !t.index_exists("slug"));
        t.remove("name");
        assert!(!t.index_exists("name"));
        t.remove_morph("owner");
        assert!(!t.index_exists(["owner_type", "owner_id"]) && !t.column_exists("owner_id"));
        t.references("author_id", "authors").foreign_key(true);
        assert!(t.foreign_key_exists("authors"));
        t.remove("author_id");
        assert!(!t.foreign_key_exists("authors"));
    });
}

/// Up to 5.2 a `transaction` block ran as it is on the way down; from 6.0 it is undone.
#[tokio::test]
async fn a_transaction_block_is_undone_from_6_0() {
    for (level, sql) in [
        (Compat::V5_2, r#"ALTER TABLE "posts" RENAME TO "entries""#),
        (Compat::V6_0, r#"ALTER TABLE "entries" RENAME TO "posts""#),
        (Compat::V6_1, r#"ALTER TABLE "entries" RENAME TO "posts""#),
    ] {
        LEVEL.set(level);
        let plan = plan_in(Dialect::Postgres, Direction::Down, |s| {
            s.compat(LEVEL.get());
            s.transaction(|s| s.rename_table("posts", "entries"));
        });
        let plan = plan.await.unwrap();
        assert!(plan.starts_with(sql), "{level:?}: {plan}");
    }
}

/// At 8.0 `t.remove_foreign_key` takes the key to the table, whatever its column.
#[tokio::test]
async fn at_8_0_the_only_key_to_the_table_is_removed() {
    fn keys(s: &mut Schema) {
        s.compat(Compat::V8_0);
        s.add_foreign_key("posts", "authors").column("n");
    }
    let plan = pg(|s| {
        keys(s);
        s.change_table("posts", |t| {
            t.remove_foreign_key("authors");
        });
    })
    .await;
    assert!(plan.contains("DROP CONSTRAINT"), "{plan}");
    // Which of several ActiveRecord removes depends on the database.
    let several = plan_in(Dialect::Postgres, Direction::Up, |s| {
        keys(s);
        s.add_foreign_key("posts", "authors").column("title");
        s.change_table("posts", |t| {
            t.remove_foreign_key("authors");
        });
    });
    let error = several.await.unwrap_err();
    assert!(
        matches!(&error, Error::Configuration(m) if m.contains("name the column")),
        "{error}"
    );
}

/// Up to 7.0 the index of a reference or column of `create_table` kept its long name, which is an error.
#[tokio::test]
async fn up_to_7_0_a_long_index_name_is_an_error() {
    const LONG: &str = "a_rather_long_table_name_for_an_index";
    let columns: [fn(&mut Schema); 2] = [
        |s| {
            s.create_table(LONG, |t| {
                t.references("another_long_reference_name_xx_id", "posts");
            });
        },
        |s| {
            s.create_table(LONG, |t| {
                t.bigint("another_long_reference_name_xx_id").index();
            });
        },
    ];
    for column in columns {
        CALL.set(column);
        let at = |level| {
            LEVEL.set(level);
            plan_in(Dialect::Postgres, Direction::Up, |s| {
                s.compat(LEVEL.get());
                CALL.get()(s);
            })
        };
        let error = at(Compat::V7_0).await.unwrap_err();
        assert!(error.to_string().contains("is too long"), "{error}");
        let plan = at(Compat::V7_1).await.unwrap();
        assert!(
            plan.contains("idx_on_another_long_reference_name_xx_id_ba6df659b6"),
            "{plan}"
        );
    }
    // `add_reference` was past the rule, in a block or not.
    let plan = pg(|s| {
        s.compat(Compat::V7_0);
        s.create_table(LONG, |t| {
            t.id();
        });
        s.change_table(LONG, |t| {
            t.references("another_long_reference_name_xx_id", "posts");
        });
    })
    .await;
    assert!(
        plan.contains("idx_on_another_long_reference_name_xx_id_ba6df659b6"),
        "{plan}"
    );
}

#[tokio::test]
async fn up_to_7_0_a_block_takes_the_conditional_options() {
    fn change(s: &mut Schema) {
        s.compat(LEVEL.get());
        s.add_index("posts", "title");
        s.change_table("posts", |t| {
            t.index("title").if_not_exists();
            t.references("o_id", "owners").if_not_exists();
            t.remove_index("n").if_exists();
        });
    }
    LEVEL.set(Compat::V7_0);
    let plan = pg(change).await;
    assert_eq!(plan.matches("index_posts_on_title").count(), 1, "{plan}");
    assert!(
        plan.contains(r#""index_posts_on_o_id""#) && !plan.contains("DROP"),
        "{plan}"
    );
    LEVEL.set(Compat::V7_1);
    let error = plan_in(Dialect::Postgres, Direction::Up, change)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("will be ignored"), "{error}");
}

/// SQLite has no sequence to fill a serial column from.
#[tokio::test]
async fn a_serial_column_is_unsupported_on_sqlite() {
    let calls: [fn(&mut Schema); 4] = [
        |s| {
            s.create_table("k", |t| {
                t.serial("n");
            });
        },
        |s| {
            s.create_table("k", |t| {
                t.bigserial("n");
            });
        },
        |s| {
            s.add_column("posts", "s", |c| {
                c.smallserial();
            });
        },
        |s| {
            s.change_column("posts", "n", |c| {
                c.serial();
            });
        },
    ];
    for call in calls {
        let refused = plan_in(Dialect::Sqlite, Direction::Up, call).await;
        assert!(
            matches!(refused, Err(Error::Unsupported { .. })),
            "{refused:?}"
        );
    }
}

/// A key is filled on SQLite too.
#[tokio::test]
async fn a_serial_key_is_filled_on_both() {
    for db in dbs("own_mn_serial").await {
        let keys: fn(&mut Schema) = |s| {
            s.create_table("made", |t| {
                t.bigserial("id").primary_key();
                t.integer("n");
            });
            s.create_table("added", |t| {
                t.integer("n");
            });
            s.add_column("added", "id", |c| {
                c.bigserial().primary_key();
            });
        };
        let one = Migrations::new().add(1, "one", F(keys));
        Migrator::new(&db, one).up().await.unwrap();
        for table in ["made", "added"] {
            run(&db, &format!("INSERT INTO {table} (n) VALUES (7), (8)")).await;
            let ids = raw::query::<(i64,)>(&format!("SELECT id FROM {table} ORDER BY id"));
            let ids = ids.all().on(&db).await.unwrap();
            assert_eq!(ids, [(1,), (2,)], "{table} {:?}", db.dialect());
        }
    }
}

/// At 4.2 a reference had no index of its own: removing it takes the column with whatever index it has.
#[tokio::test]
async fn at_4_2_a_reference_goes_with_or_without_an_index() {
    for db in dbs("own_mn_reference").await {
        let first: fn(&mut Schema) = |s| {
            for table in ["bare", "indexed", "bare_too", "indexed_too"] {
                s.create_table(table, |t| {
                    t.id();
                    let column = t.bigint("a_id").null();
                    if table.starts_with("indexed") {
                        column.index();
                    }
                });
            }
        };
        let second: fn(&mut Schema) = |s| {
            s.compat(Compat::V4_2);
            for table in ["bare", "indexed"] {
                s.remove_reference(table, "a_id", "authors").null();
            }
            for table in ["bare_too", "indexed_too"] {
                s.change_table(table, |t| {
                    t.remove_reference("a_id", "authors").null();
                });
            }
        };
        let both = || {
            Migrations::new()
                .add(1, "one", F(first))
                .add(2, "two", F(second))
        };
        Migrator::new(&db, both()).up().await.unwrap();
        for table in ["bare", "indexed", "bare_too", "indexed_too"] {
            assert!(!db.schema().column_exists(table, "a_id").await.unwrap());
        }
        Migrator::new(&db, both()).down(1).await.unwrap();
        for table in ["bare", "indexed", "bare_too", "indexed_too"] {
            assert!(db.schema().column_exists(table, "a_id").await.unwrap());
        }
    }
}

/// A block is one operation that lists the operations it runs each way.
#[test]
fn a_block_records_what_it_runs_each_way() {
    use loco_orm::migrate::RecordedOp::{self, Execute, Reversible, UpOnlyBlock};

    struct Both;
    impl Change for Both {
        fn up(&self, s: &mut Schema) {
            s.execute("up");
        }
        fn down(&self, s: &mut Schema) {
            s.execute("down");
        }
    }
    struct Table;
    impl Change for Table {
        fn change(&self, s: &mut Schema) {
            s.create_table("k", |t| {
                t.id();
            });
        }
    }
    fn texts(ops: &[RecordedOp]) -> Vec<String> {
        let text = |op: &RecordedOp| match op {
            Execute { .. } => format!("{op:?}"),
            other => panic!("{other:?}"),
        };
        ops.iter().map(text).collect()
    }
    let ways = |ops: &[RecordedOp]| match ops {
        [Reversible { up, down }] => (texts(up), texts(down)),
        [UpOnlyBlock(up)] => (texts(up), vec![]),
        other => panic!("{other:?}"),
    };
    let same = |found: (Vec<String>, Vec<String>), up: &[&str], down: &[&str]| {
        for (found, wanted) in [(&found.0, up), (&found.1, down)] {
            assert_eq!(found.len(), wanted.len(), "{found:?}");
            for (one, text) in found.iter().zip(wanted) {
                assert!(one.contains(&format!("{text:?}")), "{one}");
            }
        }
    };

    let mut s = Schema::new();
    s.reversible(|dir| {
        dir.up(|s| {
            s.execute("one");
            s.execute("two");
        });
        dir.down(|s| s.execute("three"));
    });
    assert_eq!(s.operations(), ["reversible (execute one; execute two)"]);
    same(ways(&s.recorded()), &["one", "two"], &["three"]);

    let mut s = Schema::new();
    s.up_only(|s| s.execute("one"));
    assert_eq!(s.operations(), ["up_only (execute one)"]);
    same(ways(&s.recorded()), &["one"], &[]);

    let mut s = Schema::new();
    s.revert_migration(&Both);
    assert_eq!(s.operations(), ["reversible (execute down)"]);
    same(ways(&s.recorded()), &["down"], &["up"]);

    // What can be turned round one by one is not a block.
    let mut s = Schema::new();
    s.revert_migration(&Table);
    assert!(
        matches!(s.recorded().as_slice(), [RecordedOp::DropTable { name, .. }] if name == "k"),
        "{:?}",
        s.recorded()
    );
}
