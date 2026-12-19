//! D870+ (D960): `change_column` type changes — a custom `USING` expression, `timestamp`
//! ↔ `datetime`, arrays — on PostgreSQL (`ORM_PG_URL`) and SQLite. These are the
//! `adapters/postgresql/{change_schema,array,timestamp,uuid}_test.rb` behaviours.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::{dbs, two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator};
use loco_orm::{raw, Db, Dialect};

fn base(s: &mut Schema) {
    s.create_table("strings", |t| {
        t.string("somedate").null();
    });
}

async fn plan(op: fn(&mut Schema)) -> Vec<String> {
    let db = common::sqlite().await;
    let all = Migrator::new(&db, two(F(base), F(op)))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap();
    all.into_iter()
        .filter(|l| l.contains("ALTER COLUMN") && l.contains("TYPE"))
        .collect()
}

async fn pg_type(db: &Db) -> String {
    let (t,): (String,) = raw::query(
        "SELECT data_type FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = 'strings' \
           AND column_name = 'somedate'",
    )
    .one()
    .on(db)
    .await
    .unwrap();
    t
}

#[tokio::test]
async fn using_replaces_the_default_cast() {
    let default = plan(|s| {
        s.change_column("strings", "somedate", |c| {
            c.datetime().null();
        });
    })
    .await;
    // Rails (`change_column_for_alter`): no `USING` unless `using:` or `cast_as:` is given.
    assert!(!default[0].contains("USING"), "{default:?}");
    let cast = plan(|s| {
        s.change_column("strings", "somedate", |c| {
            c.datetime().null();
        })
        .cast_as();
    })
    .await;
    assert!(
        cast[0].ends_with("USING CAST(\"somedate\" AS timestamp(6))"),
        "{cast:?}"
    );
    let custom = plan(|s| {
        s.change_column("strings", "somedate", |c| {
            c.datetime().null();
        })
        .using("CAST(\"somedate\" AS timestamp)");
    })
    .await;
    assert!(
        custom[0].ends_with("USING CAST(\"somedate\" AS timestamp)"),
        "{custom:?}"
    );
}

#[tokio::test]
async fn using_back_drives_the_revert() {
    fn op(s: &mut Schema) {
        s.change_column("strings", "somedate", |c| {
            c.datetime().null();
        })
        .from(|c| {
            c.string().null();
        })
        .using("somedate::timestamp")
        .using_back("to_char(somedate, 'YYYY-MM-DD HH24:MI:SS')");
    }
    let Some(db) = common::pg("ag_cc_back").await else {
        return;
    };
    let m = Migrator::new(&db, two(F(base), F(op)));
    m.up().await.unwrap();
    assert_eq!(pg_type(&db).await, "timestamp without time zone");
    m.down_to(1).await.unwrap();
    assert_eq!(pg_type(&db).await, "character varying");
}

#[tokio::test]
async fn string_to_timestamp_keeps_the_values() {
    fn op(s: &mut Schema) {
        s.change_column("strings", "somedate", |c| {
            c.timestamp().null();
        })
        .using("CAST(\"somedate\" AS timestamptz)");
    }
    for db in dbs("ag_cc_values").await {
        Migrator::new(&db, Migrations::new().add(1, "base", F(base)))
            .up()
            .await
            .unwrap();
        raw::execute("INSERT INTO strings (somedate) VALUES ('2026-03-01 12:00:00+00')")
            .run()
            .on(&db)
            .await
            .unwrap();
        Migrator::new(&db, two(F(base), F(op))).up().await.unwrap();
        if db.dialect() == Dialect::Postgres {
            assert_eq!(pg_type(&db).await, "timestamp with time zone");
            let (n,): (i64,) = raw::query(
                "SELECT count(*) FROM strings \
                 WHERE somedate = '2026-03-01 12:00:00+00'::timestamptz",
            )
            .one()
            .on(&db)
            .await
            .unwrap();
            assert_eq!(n, 1);
        } else {
            let (n,): (i64,) = raw::query("SELECT count(*) FROM strings")
                .one()
                .on(&db)
                .await
                .unwrap();
            assert_eq!(n, 1, "the rebuild keeps the row");
        }
    }
}

#[tokio::test]
async fn string_to_array_needs_a_cast() {
    // Rails' `change_column_cant_make_non_array_column_to_array`: PostgreSQL has no automatic
    // cast from `varchar` to an array, empty table or not; `cast_as:` (or `using:`) supplies one.
    fn plain(s: &mut Schema) {
        s.change_column("strings", "somedate", |c| {
            c.array(|e| {
                e.datetime();
            })
            .null();
        });
    }
    fn cast(s: &mut Schema) {
        s.change_column("strings", "somedate", |c| {
            c.array(|e| {
                e.datetime();
            })
            .null();
        })
        .cast_as();
    }
    let Some(db) = common::pg("ag_cc_array").await else {
        return;
    };
    assert!(Migrator::new(&db, two(F(base), F(plain)))
        .up()
        .await
        .is_err());
    let Some(db) = common::pg("ag_cc_array_cast").await else {
        return;
    };
    Migrator::new(&db, two(F(base), F(cast)))
        .up()
        .await
        .unwrap();
    assert_eq!(pg_type(&db).await, "ARRAY");
}

async fn pg_default(db: &Db, table: &str, column: &str) -> Option<String> {
    let (d,): (Option<String>,) = raw::query(
        "SELECT column_default FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = $1 AND column_name = $2",
    )
    .bind(table.to_owned())
    .bind(column.to_owned())
    .one()
    .on(db)
    .await
    .unwrap();
    d
}

#[tokio::test]
async fn change_column_swaps_a_uuid_default_function() {
    fn up(s: &mut Schema) {
        s.create_table("uuid_data_type", |t| {
            t.id();
        });
        s.add_column("uuid_data_type", "thingy", |c| {
            c.uuid().default_sql("gen_random_uuid()");
        });
    }
    fn op(s: &mut Schema) {
        s.change_column("uuid_data_type", "thingy", |c| {
            c.uuid().default_sql("md5(random()::text)::uuid");
        });
    }
    let Some(db) = common::pg("ag_cc_uuid").await else {
        return;
    };
    let m = Migrator::new(&db, two(F(up), F(op)));
    m.up_to(1).await.unwrap();
    assert_eq!(
        pg_default(&db, "uuid_data_type", "thingy").await.as_deref(),
        Some("gen_random_uuid()")
    );
    m.up().await.unwrap();
    let after = pg_default(&db, "uuid_data_type", "thingy").await.unwrap();
    assert!(after.contains("md5((random())"), "{after}");
}

#[tokio::test]
async fn array_columns_take_array_defaults_and_cannot_be_cast_blindly() {
    fn up(s: &mut Schema) {
        s.create_table("pg_arrays", |t| {
            t.id();
            t.string("a_string").null();
        });
        s.add_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.string();
            })
            .default_sql("'{}'");
        });
    }
    fn widen(s: &mut Schema) {
        s.change_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.text();
            })
            .default_sql("'{}'");
        });
    }
    fn bad(s: &mut Schema) {
        s.change_column("pg_arrays", "a_string", |c| {
            c.array(|e| {
                e.string();
            })
            .null();
        });
    }
    let Some(db) = common::pg("ag_cc_arr2").await else {
        return;
    };
    let m = Migrator::new(
        &db,
        Migrations::new()
            .add(1, "up", F(up))
            .add(2, "widen", F(widen)),
    );
    m.up().await.unwrap();
    assert_eq!(
        pg_default(&db, "pg_arrays", "snippets").await.as_deref(),
        Some("'{}'::text[]")
    );
    raw::execute("INSERT INTO pg_arrays (a_string) VALUES ('x')")
        .run()
        .on(&db)
        .await
        .unwrap();
    // A `varchar` column does not cast to `varchar[]` without a `USING`.
    let m = Migrator::new(&db, Migrations::new().add(3, "bad", F(bad)));
    m.up().await.expect_err("non-array to array needs `using`");
}
