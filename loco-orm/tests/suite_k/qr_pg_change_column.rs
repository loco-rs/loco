//! Rails `adapters/postgresql/{change_schema,uuid,array,timestamp}_test.rb` `change_column` and
//! `add_column` rows (Rails change table).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use crate::scratch;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{set_datetime_type, ColumnBuilder, DatetimeType, Migrations, Migrator};
use loco_orm::{raw, Db};

use crate::common;
use common::{two, UpOnly, F};

/// `datetime_type` is process-wide.
static SERIAL: scratch::Serial = scratch::Serial::new("qr_pg_change_column_SERIAL");

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        set_datetime_type(DatetimeType::Timestamp);
    }
}

async fn col(db: &Db, table: &str, column: &str) -> (String, String, Option<String>, String) {
    raw::query::<(String, String, Option<String>, String)>(
        "SELECT data_type, udt_name, column_default, is_nullable FROM information_schema.columns \
         WHERE table_schema = current_schema() AND table_name = $1 AND column_name = $2",
    )
    .bind(table.to_owned())
    .bind(column.to_owned())
    .one()
    .on(db)
    .await
    .unwrap()
}

fn strings(s: &mut Schema) {
    s.create_table("strings", |t| {
        t.id();
        t.string("somedate").null();
    });
}

async fn changed(name: &str, op: fn(&mut Schema)) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(&db, two(F(strings), F(op)))
        .up()
        .await
        .unwrap();
    Some(db)
}

const NAIVE: &str = "timestamp without time zone";
const TZ: &str = "timestamp with time zone";

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_string_to_date() {
    let Some(db) = changed("qr_cc_a", |s| {
        s.change_column("strings", "somedate", |c| {
            c.timestamp_naive().null();
        })
        .using("CAST(\"somedate\" AS timestamp)");
    })
    .await
    else {
        return;
    };
    assert_eq!(col(&db, "strings", "somedate").await.0, NAIVE);
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol() {
    let Some(db) = changed("qr_cc_b", |s| {
        s.change_column("strings", "somedate", |c| {
            c.timestamp_naive().null();
        })
        .cast_as();
    })
    .await
    else {
        return;
    };
    assert_eq!(col(&db, "strings", "somedate").await.0, NAIVE);
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_with_timestamptz() {
    let Some(db) = changed("qr_cc_c", |s| {
        s.change_column("strings", "somedate", |c| {
            c.timestamp().null();
        })
        .cast_as();
    })
    .await
    else {
        return;
    };
    assert_eq!(col(&db, "strings", "somedate").await.0, TZ);
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_using_datetime() {
    let _g = SERIAL.lock().await;
    let Some(db) = changed("qr_cc_d", |s| {
        s.change_column("strings", "somedate", |c| {
            c.datetime().null();
        })
        .cast_as();
    })
    .await
    else {
        return;
    };
    assert_eq!(col(&db, "strings", "somedate").await.0, NAIVE);
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_using_timestamp_with_timestamptz_as_default(
) {
    let _g = SERIAL.lock().await;
    let _r = Reset;
    set_datetime_type(DatetimeType::Timestamptz);
    let Some(db) = changed("qr_cc_e", |s| {
        s.change_column("strings", "somedate", |c| {
            c.timestamp_naive().null();
        })
        .cast_as();
    })
    .await
    else {
        return;
    };
    assert_eq!(col(&db, "strings", "somedate").await.0, NAIVE);
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_with_timestamptz_as_default(
) {
    let _g = SERIAL.lock().await;
    let _r = Reset;
    set_datetime_type(DatetimeType::Timestamptz);
    let Some(db) = changed("qr_cc_f", |s| {
        s.change_column("strings", "somedate", |c| {
            c.timestamp().null();
        })
        .cast_as();
    })
    .await
    else {
        return;
    };
    // Rails `:datetime` under `datetime_type = :timestamptz` is the timestamptz column.
    assert_eq!(col(&db, "strings", "somedate").await.0, TZ);
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_symbol_using_datetime_with_timestamptz_as_default(
) {
    let _g = SERIAL.lock().await;
    let _r = Reset;
    set_datetime_type(DatetimeType::Timestamptz);
    let Some(db) = changed("qr_cc_g", |s| {
        s.change_column("strings", "somedate", |c| {
            c.datetime().null();
        })
        .cast_as();
    })
    .await
    else {
        return;
    };
    assert_eq!(col(&db, "strings", "somedate").await.0, TZ);
}

#[tokio::test]
async fn adapters__postgresql__change_schema__test_change_type_with_array() {
    let Some(db) = changed("qr_cc_h", |s| {
        s.change_column("strings", "somedate", |c| {
            c.array(|e| {
                e.timestamp_naive();
            })
            .null();
        })
        .using("ARRAY[\"somedate\"::timestamp]");
    })
    .await
    else {
        return;
    };
    let (ty, udt, ..) = col(&db, "strings", "somedate").await;
    assert_eq!((ty.as_str(), udt.as_str()), ("ARRAY", "_timestamp"));
}

// ----- uuid_test.rb ----------------------------------------------------------------------

fn uuid_table(s: &mut Schema) {
    s.create_table("uuid_data_type", |t| {
        t.id();
    });
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_change_column_default() {
    let Some(db) = common::pg("qr_cc_u1").await else {
        return;
    };
    // `uuid_generate_v1/4` need the extension; `gen_random_uuid()` and a second built-in stand in.
    fn add(s: &mut Schema) {
        s.add_column("uuid_data_type", "thingy", |c| {
            c.uuid().default_sql("gen_random_uuid()");
        });
    }
    fn change(s: &mut Schema) {
        s.change_column("uuid_data_type", "thingy", |c| {
            c.uuid().default_sql("md5(random()::text)::uuid");
        });
    }
    let m = Migrator::new(
        &db,
        Migrations::new()
            .add(1, "t", F(uuid_table))
            .add(2, "a", F(add))
            .add(3, "c", F(change)),
    );
    m.up_to(2).await.unwrap();
    assert_eq!(
        col(&db, "uuid_data_type", "thingy").await.2.as_deref(),
        Some("gen_random_uuid()")
    );
    m.up().await.unwrap();
    assert!(col(&db, "uuid_data_type", "thingy")
        .await
        .2
        .unwrap()
        .contains("md5((random())"));
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_add_column_with_null_true_and_default_nil() {
    let Some(db) = common::pg("qr_cc_u2").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "t",
            UpOnly(|s| {
                s.create_table("uuid_data_type", |t| {
                    t.id();
                });
                s.add_column("uuid_data_type", "thingy", |c| {
                    c.uuid().null().default(DefaultValue::none());
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let (_, _, default, nullable) = col(&db, "uuid_data_type", "thingy").await;
    assert_eq!(nullable, "YES");
    assert_eq!(default, None);
}

#[tokio::test]
async fn adapters__postgresql__uuid__test_add_column_with_default_array() {
    let Some(db) = common::pg("qr_cc_u3").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "t",
            UpOnly(|s| {
                s.create_table("uuid_data_type", |t| {
                    t.id();
                });
                s.add_column("uuid_data_type", "thingy", |c| {
                    c.array(|e| {
                        e.uuid();
                    })
                    .default(Vec::<loco_orm::Uuid>::new());
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let (ty, udt, default, _) = col(&db, "uuid_data_type", "thingy").await;
    assert_eq!((ty.as_str(), udt.as_str()), ("ARRAY", "_uuid"));
    assert_eq!(default.as_deref(), Some("'{}'::uuid[]"));
}

// ----- array_test.rb ---------------------------------------------------------------------

fn pg_arrays(s: &mut Schema) {
    s.create_table("pg_arrays", |t| {
        t.id();
        t.string("a_string").null();
        t.array("tags", |e| {
            e.string();
        })
        .null();
    });
}

async fn arrays(name: &str, op: fn(&mut Schema)) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(&db, two(F(pg_arrays), F(op)))
        .up()
        .await
        .unwrap();
    Some(db)
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_with_array() {
    let Some(db) = arrays("qr_cc_r1", |s| {
        s.add_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.string();
            })
            .default(Vec::<String>::new());
        });
        s.change_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.text();
            })
            .default(Vec::<String>::new());
        });
    })
    .await
    else {
        return;
    };
    let (ty, udt, default, _) = col(&db, "pg_arrays", "snippets").await;
    assert_eq!((ty.as_str(), udt.as_str()), ("ARRAY", "_text"));
    assert_eq!(default.as_deref(), Some("'{}'::text[]"));
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_from_non_array_to_array() {
    let Some(db) = arrays("qr_cc_r2", |s| {
        s.add_column("pg_arrays", "snippets", |c| {
            c.string().null();
        });
        s.change_column("pg_arrays", "snippets", |c| {
            c.array(|e| {
                e.text();
            })
            .default(Vec::<String>::new());
        })
        .using("string_to_array(\"snippets\", ',')");
    })
    .await
    else {
        return;
    };
    let (ty, udt, default, _) = col(&db, "pg_arrays", "snippets").await;
    assert_eq!((ty.as_str(), udt.as_str()), ("ARRAY", "_text"));
    assert_eq!(default.as_deref(), Some("'{}'::text[]"));
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_cant_make_non_array_column_to_array() {
    let Some(db) = common::pg("qr_cc_r3").await else {
        return;
    };
    Migrator::new(&db, Migrations::new().add(1, "t", F(pg_arrays)))
        .up()
        .await
        .unwrap();
    raw::execute("INSERT INTO pg_arrays (a_string) VALUES ('x')")
        .run()
        .on(&db)
        .await
        .unwrap();
    fn bad(s: &mut Schema) {
        s.change_column("pg_arrays", "a_string", |c| {
            c.array(|e| {
                e.string();
            })
            .null();
        });
    }
    Migrator::new(&db, Migrations::new().add(2, "bad", F(bad)))
        .up()
        .await
        .expect_err("a string column does not cast to an array");
}

#[tokio::test]
async fn adapters__postgresql__array__test_change_column_default_with_array() {
    let Some(db) = arrays("qr_cc_r4", |s| {
        s.change_column_default(
            "pg_arrays",
            "tags",
            DefaultValue::none(),
            Vec::<String>::new(),
        );
    })
    .await
    else {
        return;
    };
    assert_eq!(
        col(&db, "pg_arrays", "tags").await.2.as_deref(),
        Some("'{}'::character varying[]")
    );
}

// ----- timestamp_test.rb -----------------------------------------------------------------

fn times(s: &mut Schema) {
    s.create_table("postgresql_timestamp_with_zones", |t| {
        t.id();
    });
}

async fn add_times(name: &str, op: fn(&mut Schema)) -> Option<Db> {
    let db = common::pg(name).await?;
    Migrator::new(&db, two(F(times), F(op))).up().await.unwrap();
    Some(db)
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_adds_column_as_timestamp() {
    let _g = SERIAL.lock().await;
    let Some(db) = add_times("qr_cc_t1", |s| {
        s.add_column("postgresql_timestamp_with_zones", "times", |c| {
            c.datetime().null();
        });
    })
    .await
    else {
        return;
    };
    assert_eq!(
        col(&db, "postgresql_timestamp_with_zones", "times").await.0,
        NAIVE
    );
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_adds_column_as_timestamptz_if_datetime_type_changed()
{
    let _g = SERIAL.lock().await;
    let _r = Reset;
    set_datetime_type(DatetimeType::Timestamptz);
    let Some(db) = add_times("qr_cc_t2", |s| {
        s.add_column("postgresql_timestamp_with_zones", "times", |c| {
            c.datetime().null();
        });
    })
    .await
    else {
        return;
    };
    assert_eq!(
        col(&db, "postgresql_timestamp_with_zones", "times").await.0,
        TZ
    );
}

#[tokio::test]
async fn adapters__postgresql__timestamp__test_adds_column_as_custom_type() {
    let _g = SERIAL.lock().await;
    let _r = Reset;
    let Some(db) = common::pg("qr_cc_t3").await else {
        return;
    };
    // gap: no typed `create_enum` with schema-local use in this test's raw DDL path.
    raw::execute("CREATE TYPE custom_time_format AS ENUM ('past', 'present', 'future')")
        .run()
        .on(&db)
        .await
        .unwrap();
    set_datetime_type(DatetimeType::Named("custom_time_format"));
    Migrator::new(
        &db,
        two(
            F(times),
            F(|s| {
                s.add_column("postgresql_timestamp_with_zones", "times", |c| {
                    c.datetime().null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let (ty, udt, ..) = col(&db, "postgresql_timestamp_with_zones", "times").await;
    assert_eq!(
        (ty.as_str(), udt.as_str()),
        ("USER-DEFINED", "custom_time_format")
    );
}

/// The values a column takes, as the database checks them.
async fn list(db: &Db) -> Vec<(String, String)> {
    raw::query::<(String, String)>(
        "SELECT conname::text, pg_get_constraintdef(oid) FROM pg_constraint \
         WHERE conrelid = 'strings'::regclass AND contype = 'c' ORDER BY 1",
    )
    .all()
    .on(db)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_new_list_of_values_replaces_the_old_one() {
    fn values(s: &mut Schema, values: &[&'static str], before: &[&'static str]) {
        let of = |values: &[&'static str]| {
            let values = values.to_vec();
            move |c: &mut ColumnBuilder| {
                if values.is_empty() {
                    c.string();
                } else {
                    c.enum_text(values.clone());
                }
            }
        };
        s.change_column("strings", "somedate", of(values))
            .from(of(before));
    }
    let Some(db) = common::pg("qr_cc_list").await else {
        return;
    };
    let migrator = Migrator::new(
        &db,
        Migrations::new()
            .add(1, "strings", F(strings))
            .add(2, "listed", F(|s: &mut Schema| values(s, &["a", "b"], &[])))
            .add(
                3,
                "longer",
                F(|s: &mut Schema| values(s, &["a", "b", "c"], &["a", "b"])),
            )
            .add(
                4,
                "free",
                F(|s: &mut Schema| values(s, &[], &["a", "b", "c"])),
            ),
    );
    migrator.up().await.unwrap();
    assert_eq!(list(&db).await, []);
    let expected = |values: &[&str]| {
        let all: Vec<_> = values
            .iter()
            .map(|v| format!("'{v}'::character varying"))
            .collect();
        let all = all.join(", ");
        let check = format!("CHECK (((somedate)::text = ANY ((ARRAY[{all}])::text[])))");
        vec![("strings_somedate_check".to_owned(), check)]
    };
    migrator.down(1).await.unwrap();
    assert_eq!(list(&db).await, expected(&["a", "b", "c"]));
    raw::execute("INSERT INTO strings (somedate) VALUES ('c')")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO strings (somedate) VALUES ('d')")
        .run()
        .on(&db)
        .await
        .unwrap_err();
    raw::execute("DELETE FROM strings")
        .run()
        .on(&db)
        .await
        .unwrap();
    migrator.down(1).await.unwrap();
    assert_eq!(list(&db).await, expected(&["a", "b"]));
    migrator.down(1).await.unwrap();
    assert_eq!(list(&db).await, []);
}
