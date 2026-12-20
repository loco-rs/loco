//! KPI 12 migration coverage (D930): every `migrate.*` operation and runner verb once, on a
//! table that already holds rows, in the contexts that matter for the runner's own connection:
//! the pool, a pool of one connection, a current-thread runtime and two runners at once, plus
//! the faults a migration meets (a failed statement, a violated constraint, a held lock).
//! SQLite always; PostgreSQL when `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;
use super::scratch;

use std::time::Duration;

use common::{snapshot, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{MigrationState, Migrator};
use loco_orm::{raw, ConnectOptions, Db, Error};

/// Every operation, reversible, in an order that keeps each step valid.
fn all() -> Migrations {
    Migrations::new()
        .add(
            1,
            "create_authors",
            F(|s| {
                s.create_table("km_authors", |t| {
                    t.id();
                    t.string("name");
                    t.string("email").null();
                });
            }),
        )
        .add(
            2,
            "create_posts",
            F(|s| {
                s.create_table("km_posts", |t| {
                    t.id();
                    t.string("title");
                });
            }),
        )
        .add(
            3,
            "create_tmp",
            F(|s| {
                s.create_table("km_tmp", |t| {
                    t.id();
                });
            }),
        )
        .add(
            4,
            "add_years",
            F(|s| {
                s.add_column("km_authors", "age", |c| {
                    c.integer().default(7);
                });
            }),
        )
        .add(
            5,
            "index_name",
            F(|s| {
                s.add_index("km_authors", ["name"]);
            }),
        )
        .add(
            6,
            "reference_author",
            F(|s| {
                s.add_reference("km_posts", "author_id", "km_authors")
                    .foreign_key(true)
                    .null();
            }),
        )
        .add(
            7,
            "rename_age",
            F(|s| s.rename_column("km_authors", "age", "years")),
        )
        .add(
            8,
            "raw",
            F(|s| {
                s.execute_with_down("CREATE TABLE km_raw (id integer)", "DROP TABLE km_raw");
            }),
        )
        .add(
            9,
            "create_mood",
            F(|s| s.create_enum("km_mood", ["sad", "ok"])),
        )
        .add(
            10,
            "drop_mood",
            F(|s| s.drop_enum("km_mood", ["sad", "ok"])),
        )
        .add(
            11,
            "unindex_name",
            F(|s| {
                s.remove_index("km_authors", ["name"]);
            }),
        )
        .add(
            12,
            "unreference_author",
            F(|s| {
                s.remove_reference("km_posts", "author_id", "km_authors")
                    .foreign_key(true)
                    .null();
            }),
        )
        .add(
            13,
            "drop_email",
            F(|s| {
                s.remove_column_with("km_authors", "email", |c| {
                    c.string().null();
                });
            }),
        )
        .add(
            14,
            "drop_tmp",
            F(|s| {
                s.drop_table_with("km_tmp", |t| {
                    t.id();
                });
            }),
        )
}

const N: usize = 14;

/// The runner verbs and every operation over populated tables.
#[allow(
    clippy::cast_possible_wrap,
    reason = "the test values are small and in range"
)]
async fn battery(db: &Db) -> loco_orm::Result<()> {
    let m = Migrator::new(db, all());
    all().check_reversible()?; // runner.auto_invert: every operation inverts
    assert_eq!(m.current_version().await?, None);
    let pending = m.status().await?;
    assert_eq!(pending.len(), N);
    assert!(pending.iter().all(|s| s.state == MigrationState::Pending));

    // The tables exist and hold rows before the column, index and reference operations run.
    m.up_to(3).await?;
    for n in ["ann", "bob", "cy"] {
        raw::execute(&format!(
            "INSERT INTO km_authors (name, email) VALUES ('{n}', '{n}@x')"
        ))
        .run()
        .on(db)
        .await?;
    }
    for t in ["p1", "p2"] {
        raw::execute(&format!("INSERT INTO km_posts (title) VALUES ('{t}')"))
            .run()
            .on(db)
            .await?;
    }
    let rows = |sql: &'static str| async move { raw::query::<(i64,)>(sql).first().on(db).await };

    // runner.up over the populated schema
    let applied = m.up().await?;
    assert_eq!(applied.len(), N - 3);
    assert_eq!(m.current_version().await?, Some(N as i64));
    assert_eq!(rows("SELECT count(*) FROM km_authors").await?, Some((3,)));
    assert_eq!(rows("SELECT count(*) FROM km_posts").await?, Some((2,)));
    // add_column default, rename_column: the existing rows took the default and kept it
    assert_eq!(
        rows("SELECT sum(years) FROM km_authors").await?,
        Some((21,))
    );
    assert!(m
        .status()
        .await?
        .iter()
        .all(|s| s.state == MigrationState::Applied));
    assert!(m.status_table().await?.contains("up"));
    let after_up = snapshot(db).await;

    // runner.down and runner.redo: one step back and forth, the schema returns
    assert_eq!(m.down(1).await?.len(), 1);
    assert_ne!(snapshot(db).await, after_up);
    assert_eq!(m.up().await?.len(), 1);
    assert_eq!(snapshot(db).await, after_up);
    assert_eq!(m.redo(3).await?.len(), 6);
    assert_eq!(snapshot(db).await, after_up);
    assert_eq!(rows("SELECT count(*) FROM km_authors").await?, Some((3,)));

    // down through the reference, the index, the rename and the column: rows survive
    assert_eq!(m.down_to(3).await?.len(), N - 3);
    assert_eq!(rows("SELECT count(*) FROM km_authors").await?, Some((3,)));
    assert_eq!(rows("SELECT count(*) FROM km_posts").await?, Some((2,)));
    m.up().await?;
    assert_eq!(snapshot(db).await, after_up);

    // runner.down to nothing leaves no table behind
    assert_eq!(m.down_to(0).await?.len(), N);
    assert_eq!(m.current_version().await?, None);
    let left: Vec<String> = snapshot(db)
        .await
        .into_iter()
        .filter(|l| !l.contains("schema_migrations"))
        .collect();
    assert!(left.is_empty(), "{left:?}");

    // runner.reset: drop everything, migrate from zero
    m.up().await?;
    raw::execute("INSERT INTO km_authors (name) VALUES ('late')")
        .run()
        .on(db)
        .await?;
    assert_eq!(m.reset().await?.len(), N);
    assert_eq!(rows("SELECT count(*) FROM km_authors").await?, Some((0,)));
    assert_eq!(snapshot(db).await, after_up);
    Ok(())
}

// Prefixes differ from kpi12_misc.rs, which uses the same `each_db` names in this binary.
async fn each_db(
    name: &str,
    opts: impl Fn(ConnectOptions) -> ConnectOptions,
) -> scratch::Held<Vec<(&'static str, Db)>> {
    let mut out = Vec::new();
    let dir = scratch::path(format!("kpi12mig_{name}_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&dir);
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    out.push((
        "sqlite",
        Db::connect_with(opts(ConnectOptions::new(&url)))
            .await
            .unwrap(),
    ));
    if let Ok(pg_url) = crate::common::pg_server_url() {
        let admin = Db::connect(&pg_url).await.unwrap();
        let schema = format!("kmig_{name}");
        for sql in [
            format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
            format!("CREATE SCHEMA {schema}"),
        ] {
            raw::execute(&sql).run().on(&admin).await.unwrap();
        }
        let o = opts(
            ConnectOptions::new(&pg_url)
                .session_variable("search_path", loco_orm::SessionValue::Text(schema)),
        );
        out.push(("postgres", Db::connect_with(o).await.unwrap()));
    }
    scratch::Held::new(out, [dir])
}

#[tokio::test]
async fn migrate_pool() {
    for (_, db) in each_db("pool", |o| o).await {
        battery(&db).await.unwrap();
    }
}

#[tokio::test]
async fn migrate_pool_size_1() {
    for (_, db) in each_db("one", |o| o.max_connections(1)).await {
        battery(&db).await.unwrap();
    }
}

#[tokio::test(flavor = "current_thread")]
async fn migrate_current_thread() {
    for (_, db) in each_db("cct", |o| o).await {
        battery(&db).await.unwrap();
    }
}

/// Two runners start together: between them every migration is applied exactly once.
#[allow(
    clippy::cast_possible_wrap,
    reason = "the test values are small and in range"
)]
#[tokio::test]
async fn migrate_two_runners() {
    for (d, db) in each_db("two", |o| o.max_connections(4)).await {
        let a = Migrator::new(&db, all());
        let b = Migrator::new(&db, all());
        let (x, y) = tokio::join!(a.up(), b.up());
        let (x, y) = (x.unwrap(), y.unwrap());
        assert_eq!(x.len() + y.len(), N, "{d}");
        assert_eq!(a.current_version().await.unwrap(), Some(N as i64));
    }
}

/// PostgreSQL holds an advisory lock across a run: a second runner that cannot get it in time
/// fails typed, and the first finishes.
#[tokio::test]
async fn migrate_lock_held_pg() {
    for (d, db) in each_db("held", |o| o.max_connections(4)).await {
        if d != "postgres" {
            continue;
        }
        // A marker no other test binary shares, so the wait below sees only this holder. `F` holds a
        // plain `fn`, so the marker lives in a static.
        static MARKER: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        let marker = MARKER
            .get_or_init(|| {
                format!(
                    "km_held_{}_{}",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_nanos()
                )
            })
            .clone();
        let slow = Migrations::new().add(
            1,
            "slow",
            F(|s| {
                let sql = format!("SELECT pg_sleep(1.5) /* {} */", MARKER.get().unwrap());
                s.execute_with_down(&sql, "SELECT 1");
            }),
        );
        let holder = Migrator::new(&db, slow.clone());
        let waiter = Migrator::new(&db, slow).lock_timeout(Duration::from_millis(200));
        let (first, second) = tokio::join!(holder.up(), async {
            // Start once the holder is inside its migration (so it holds the lock), not after a
            // fixed delay a loaded machine can overrun.
            for _ in 0..500 {
                let (n,): (i64,) = raw::query(
                    "SELECT count(*) FROM pg_stat_activity \
                     WHERE state = 'active' AND pid <> pg_backend_pid() AND query LIKE $1",
                )
                .bind(format!("%pg_sleep(1.5) /* {marker} */%"))
                .one()
                .on(&db)
                .await
                .unwrap();
                if n > 0 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            waiter.up().await
        });
        assert_eq!(first.unwrap().len(), 1);
        assert!(matches!(second, Err(Error::MigrationLocked)), "{second:?}");
        // The lock is free again: the waiter finds nothing pending. Under heavy load the holder's
        // session can take a moment to release it, so retry briefly while it is still held.
        let mut last = waiter.up().await;
        for _ in 0..50 {
            if !matches!(last, Err(Error::MigrationLocked)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            last = waiter.up().await;
        }
        assert!(last.unwrap().is_empty());
    }
}

/// A failed statement leaves the schema as it was and the migration pending; a later runner
/// with the statement fixed applies it.
#[tokio::test]
async fn migrate_failed_statement() {
    for (_, db) in each_db("fail", |o| o).await {
        let bad = Migrations::new()
            .add(
                1,
                "ok",
                F(|s| {
                    s.create_table("km_f1", |t| {
                        t.id();
                    });
                }),
            )
            .add(
                2,
                "bad",
                F(|s| {
                    s.create_table("km_f2", |t| {
                        t.id();
                    });
                    s.execute("THIS IS NOT SQL");
                }),
            );
        let m = Migrator::new(&db, bad);
        assert!(m.up().await.is_err());
        assert_eq!(m.current_version().await.unwrap(), Some(1));
        let status = m.status().await.unwrap();
        assert_eq!(status[1].state, MigrationState::Pending);
        let tables = snapshot(&db).await;
        assert!(tables.iter().all(|l| !l.contains("km_f2")), "{tables:?}");
    }
}

/// Constraint violations met by a migration over populated tables: a NOT NULL column with no
/// default, a unique index over duplicates, and a dropped table that others still reference.
#[tokio::test]
async fn migrate_violations() {
    for (d, db) in each_db("viol", |o| o).await {
        let base = Migrations::new().add(
            1,
            "base",
            F(|s| {
                s.create_table("km_parents", |t| {
                    t.id();
                    t.string("name");
                });
                s.create_table("km_kids", |t| {
                    t.id();
                    t.references("parent_id", "km_parents").foreign_key(true);
                });
            }),
        );
        Migrator::new(&db, base.clone()).up().await.unwrap();
        for _ in 0..2 {
            raw::execute("INSERT INTO km_parents (name) VALUES ('dup')")
                .run()
                .on(&db)
                .await
                .unwrap();
        }
        raw::execute("INSERT INTO km_kids (parent_id) VALUES (1)")
            .run()
            .on(&db)
            .await
            .unwrap();
        let before = snapshot(&db).await;
        let bads: [(&str, Migrations); 3] = [
            (
                "not_null",
                base.clone().add(
                    2,
                    "nn",
                    F(|s| {
                        s.add_column("km_parents", "code", |c| {
                            c.string();
                        });
                    }),
                ),
            ),
            (
                "unique",
                base.clone().add(
                    2,
                    "uq",
                    F(|s| {
                        s.add_index("km_parents", ["name"]).unique();
                    }),
                ),
            ),
            (
                "fk",
                base.clone()
                    .add(2, "drop", F(|s| s.drop_table("km_parents"))),
            ),
        ];
        for (what, set) in bads {
            let m = Migrator::new(&db, set);
            let err = m.up().await;
            // SQLite drops a table whose rows are referenced only when foreign keys are off;
            // with them on (the default here) it fails like PostgreSQL.
            assert!(err.is_err(), "{d} {what}: {err:?}");
            assert_eq!(snapshot(&db).await, before, "{d} {what}");
            assert_eq!(m.current_version().await.unwrap(), Some(1), "{d} {what}");
        }
    }
}

/// One migration of `n` statements, each creating a table; the statement at `slow_at` first
/// runs a statement that outlasts the timeout, so the runner's future is dropped inside it,
/// after `slow_at - 1` statements have run. `slow_at == 0` is the fixed migration.
struct Cut {
    n: usize,
    slow_at: usize,
    slow: &'static str,
}
impl Change for Cut {
    fn change(&self, s: &mut Schema) {
        for k in 1..=self.n {
            if k == self.slow_at {
                s.execute_with_down(self.slow, "SELECT 1");
            }
            let name: &'static str = Box::leak(format!("km_cut_{k}").into_boxed_str());
            s.create_table(name, |t| {
                t.id();
            });
        }
    }
}

/// The runner dies between two statements of a migration, for every statement: the future is
/// dropped while statement `i` of `n` runs. The migration leaves no trace (no table, no
/// version), the lock it held is free, and a fresh runner applies it whole.
#[tokio::test]
async fn migrate_interrupted() {
    const N: usize = 4;
    for (d, db) in each_db("cut", |o| o.max_connections(4)).await {
        let slow = match d {
            "postgres" => "SELECT pg_sleep(3)",
            _ => "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM c WHERE x < 15000000) SELECT count(*) FROM c",
        };
        for i in 1..=N {
            let cut = Migrator::new(
                &db,
                Migrations::new().add(
                    1,
                    "cut",
                    Cut {
                        n: N,
                        slow_at: i,
                        slow,
                    },
                ),
            );
            let r = tokio::time::timeout(Duration::from_millis(400), cut.up()).await;
            assert!(r.is_err(), "{d} i={i}: finished before the timeout: {r:?}");
            drop(cut);
            let fresh = Migrator::new(
                &db,
                Migrations::new().add(
                    1,
                    "cut",
                    Cut {
                        n: N,
                        slow_at: 0,
                        slow,
                    },
                ),
            );
            // the interrupted run left nothing behind
            let tables = snapshot(&db).await;
            assert!(
                tables.iter().all(|l| !l.contains("km_cut_")),
                "{d} i={i}: partial migration {tables:?}"
            );
            assert_eq!(fresh.current_version().await.unwrap(), None, "{d} i={i}");
            // a fresh runner applies it whole, then it is rolled back for the next i
            assert_eq!(fresh.up().await.unwrap().len(), 1, "{d} i={i}");
            let tables = snapshot(&db).await;
            for k in 1..=N {
                let t = format!("|km_cut_{k}|");
                assert!(
                    tables.iter().any(|l| l.contains(&t)),
                    "{d} i={i}: {tables:?}"
                );
            }
            assert_eq!(fresh.down(1).await.unwrap().len(), 1, "{d} i={i}");
        }
    }
}
