//! A SQLite table rebuild keeps the rows that reference the table, whichever operation needs it
//! and however the operation is nested (`change_table_bulk`, `add_timestamps`, `revert`).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::{NoTx, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::{raw, Db, Error};

type Step = fn(&mut Schema);

fn base(s: &mut Schema) {
    s.create_enum("tier", ["low", "high"]);
    s.create_table("owners", |t| {
        t.id();
    });
    s.create_table("parents", |t| {
        t.id();
        t.string("name");
        t.integer("rank").default(1);
        t.text("note").null();
        t.bigint("owner_id").null();
        t.bigint("other_id").null();
        t.enum_native("tier", "tier").null();
        t.timestamps();
        t.foreign_key("owners").column("owner_id");
        t.check_constraint("rank_positive", "rank > 0");
    });
    s.create_table("cascades", |t| {
        t.id();
        t.references("parent_id", "parents")
            .foreign_key(true)
            .on_delete(OnDelete::Cascade);
    });
    s.create_table("grandchildren", |t| {
        t.id();
        t.references("cascade_id", "cascades")
            .foreign_key(true)
            .on_delete(OnDelete::Cascade);
    });
    s.create_table("nullifies", |t| {
        t.id();
        t.references("parent_id", "parents")
            .null()
            .foreign_key(true)
            .on_delete(OnDelete::SetNull);
    });
    s.create_table("restricts", |t| {
        t.id();
        t.references("parent_id", "parents")
            .foreign_key(true)
            .on_delete(OnDelete::Restrict);
    });
}

async fn sql(db: &Db, text: &str) {
    raw::execute(text).run().on(db).await.unwrap();
}

async fn seeded(children: &[&str]) -> Db {
    let db = common::sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "base", F(base)))
        .up()
        .await
        .unwrap();
    sql(&db, "INSERT INTO owners DEFAULT VALUES").await;
    sql(
        &db,
        "INSERT INTO parents (name, note, owner_id, tier, created_at, updated_at) VALUES \
         ('a', 'x', 1, 'low', '2026-01-01', '2026-01-01'), \
         ('b', 'y', 1, 'high', '2026-01-01', '2026-01-01')",
    )
    .await;
    for table in children {
        sql(
            &db,
            &format!("INSERT INTO {table} (parent_id) VALUES (1), (2), (2)"),
        )
        .await;
    }
    if children.contains(&"cascades") {
        sql(
            &db,
            "INSERT INTO grandchildren (cascade_id) VALUES (1), (3)",
        )
        .await;
    }
    db
}

/// Rows of each referencing table that still name their parent, then parents.
async fn rows(db: &Db) -> [i64; 5] {
    let mut out = [0; 5];
    for (at, q) in [
        "SELECT COUNT(parent_id) FROM cascades",
        "SELECT COUNT(cascade_id) FROM grandchildren",
        "SELECT COUNT(parent_id) FROM nullifies",
        "SELECT COUNT(parent_id) FROM restricts",
        "SELECT COUNT(*) FROM parents",
    ]
    .into_iter()
    .enumerate()
    {
        out[at] = raw::query::<(i64,)>(q).one().on(db).await.unwrap().0;
    }
    out
}

/// Every operation on the referenced table, alone and nested.
fn steps() -> Vec<(&'static str, Step)> {
    vec![
        ("add_column", |s| {
            s.add_column("parents", "extra", |c| {
                c.string().null();
            });
        }),
        ("add_column rebuilt", |s| {
            s.add_column("parents", "extra", |c| {
                c.datetime().null().default_sql("CURRENT_TIMESTAMP");
            });
        }),
        ("add_column generated", |s| {
            s.add_column("parents", "twice", |c| {
                c.integer().generated("rank * 2");
            });
        }),
        ("remove_column", |s| {
            s.remove_column_with("parents", "note", |c| {
                c.text().null();
            });
        }),
        ("rename_column", |s| {
            s.rename_column("parents", "owner_id", "keeper_id");
        }),
        ("rename_table", |s| s.rename_table("parents", "elders")),
        ("change_column", |s| {
            s.change_column("parents", "rank", |c| {
                c.bigint().default(1);
            })
            .from(|c| {
                c.integer().default(1);
            });
        }),
        ("change_column_null", |s| {
            s.change_column_null("parents", "note", false);
        }),
        ("change_column_default", |s| {
            s.change_column_default("parents", "rank", 1, 5);
        }),
        ("add_check_constraint", |s| {
            s.add_check_constraint("parents", "named", "name <> ''");
        }),
        ("remove_check_constraint", |s| {
            s.remove_check_constraint("parents", "rank_positive", "rank > 0");
        }),
        ("add_foreign_key", |s| {
            s.add_foreign_key("parents", "owners").column("other_id");
        }),
        ("remove_foreign_key", |s| {
            s.remove_foreign_key("parents", "owners").column("owner_id");
        }),
        ("add_reference", |s| {
            s.add_reference("parents", "second_id", "owners")
                .null()
                .foreign_key(true);
        }),
        ("remove_reference", |s| {
            s.remove_reference("parents", "owner_id", "owners")
                .null()
                .index(false)
                .foreign_key(true);
        }),
        ("add_index", |s| {
            s.add_index("parents", "name");
        }),
        ("add_enum_value", |s| {
            s.add_enum_value("tier", "top");
        }),
        ("remove_timestamps", |s| {
            s.remove_timestamps_with("parents", |c| {
                c.null();
            });
        }),
        ("revert add", |s| {
            s.revert(|s| {
                s.add_column("parents", "note", |c| {
                    c.text().null();
                });
            });
        }),
        ("change_table", |s| {
            s.change_table("parents", |t| {
                t.remove_timestamps().null();
                t.change_default("rank", 1, 5);
            });
        }),
        ("change_table_bulk", |s| {
            s.change_table_bulk("parents", |t| {
                t.change_default("rank", 1, 5);
                t.change_null("note", false);
            });
        }),
        ("bulk timestamps", |s| {
            s.change_table_bulk("parents", |t| {
                t.string("extra").null();
                t.remove_timestamps().null();
            });
        }),
        ("revert bulk", |s| {
            s.revert(|s| {
                s.change_table_bulk("parents", |t| {
                    t.change_default("rank", 5, 1);
                });
            });
        }),
        ("two tables", |s| {
            s.change_table_bulk("cascades", |t| {
                t.string("label").default_sql("lower('X')");
            });
            s.change_table_bulk("parents", |t| {
                t.change_default("rank", 1, 5);
            });
        }),
    ]
}

/// `add_enum_value` alone has no inverse.
fn reversible(name: &str) -> bool {
    name != "add_enum_value"
}

#[tokio::test]
async fn every_operation_keeps_the_referencing_rows() {
    let mut failures = Vec::new();
    // Without a RESTRICT child too: it turns the lost rows of the others into an error.
    for children in [
        &["cascades", "nullifies"][..],
        &["cascades", "nullifies", "restricts"][..],
    ] {
        for (name, step) in steps() {
            for transactional in [true, false] {
                let db = seeded(children).await;
                let before = rows(&db).await;
                let migrations = Migrations::new().add(1, "base", F(base));
                let migrations = if transactional {
                    migrations.add(2, "step", F(step))
                } else {
                    migrations.add(2, "step", NoTx(step))
                };
                let m = Migrator::new(&db, migrations);
                let case = format!(
                    "{name}, {} child tables, tx {transactional}",
                    children.len()
                );
                if let Err(e) = m.up().await {
                    failures.push(format!("{case}: up: {e}"));
                    continue;
                }
                if name != "rename_table" {
                    let after = rows(&db).await;
                    if after != before {
                        failures.push(format!("{case}: up: {before:?} -> {after:?}"));
                        continue;
                    }
                }
                if !reversible(name) {
                    continue;
                }
                if let Err(e) = m.down(1).await {
                    failures.push(format!("{case}: down: {e}"));
                    continue;
                }
                let after = rows(&db).await;
                if after != before {
                    failures.push(format!("{case}: down: {before:?} -> {after:?}"));
                }
                // The constraint is enforced again on the migrator's connection.
                let err = raw::execute("INSERT INTO cascades (parent_id) VALUES (99)")
                    .run()
                    .on(&db)
                    .await
                    .unwrap_err();
                assert!(
                    matches!(err, Error::ForeignKeyViolation(_)),
                    "{case}: {err:?}"
                );
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[tokio::test]
async fn timestamps_added_after_the_rows_keep_the_referencing_rows() {
    fn bare(s: &mut Schema) {
        s.create_table("parents", |t| {
            t.id();
        });
        s.create_table("cascades", |t| {
            t.id();
            t.references("parent_id", "parents")
                .foreign_key(true)
                .on_delete(OnDelete::Cascade);
        });
    }
    let db = common::sqlite().await;
    let first = || Migrations::new().add(1, "bare", F(bare));
    Migrator::new(&db, first()).up().await.unwrap();
    sql(&db, "INSERT INTO parents DEFAULT VALUES").await;
    sql(&db, "INSERT INTO cascades (parent_id) VALUES (1), (1)").await;
    let count = || async {
        raw::query::<(i64,)>("SELECT COUNT(*) FROM cascades")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0
    };
    let m = Migrator::new(
        &db,
        first().add(
            2,
            "stamps",
            F(|s| {
                s.add_timestamps_with("parents", |c| {
                    c.null();
                });
            }),
        ),
    );
    m.up().await.unwrap();
    assert_eq!(count().await, 2);
    m.down(1).await.unwrap();
    assert_eq!(count().await, 2);
}
