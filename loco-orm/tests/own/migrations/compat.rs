//! What a migration written for an older release makes, as `ActiveRecord::Migration[x.y]` does.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{DatetimeType, DumpOptions};
use loco_orm::Dialect;

use super::common::{dbs, sqlite, F};
use super::run;

/// The statements `call` runs on PostgreSQL.
async fn plan(call: fn(&mut Schema)) -> String {
    let db = sqlite().await;
    let one = Migrations::new().add(1, "one", F(call));
    let plan = Migrator::new(&db, one).plan(Direction::Up, Dialect::Postgres);
    plan.unwrap()[1..].join(";\n")
}

/// `call` made `old` up to release `last`, and `new` in `next`, the release after it.
macro_rules! changed_after {
    ($last:ident, $next:ident, $call:expr, $old:expr, $new:expr) => {{
        let old = plan(|s| {
            s.compat(Compat::$last);
            let call: fn(&mut Schema) = $call;
            call(s);
        })
        .await;
        let new = plan(|s| {
            s.compat(Compat::$next);
            let call: fn(&mut Schema) = $call;
            call(s);
        })
        .await;
        assert!(old.contains($old), "{}: {old}", stringify!($last));
        assert!(!old.contains($new), "{}: {old}", stringify!($last));
        assert!(new.contains($new), "{}: {new}", stringify!($next));
        assert!(!new.contains($old), "{}: {new}", stringify!($next));
    }};
}

/// Keys and references were integers up to 5.0, and `uuid` keys came from another function.
#[tokio::test]
async fn keys_were_integers_up_to_5_0() {
    changed_after!(
        V5_0,
        V5_1,
        |s| s.create_table("books", |t| {
            t.id();
        }),
        r#""id" serial PRIMARY KEY"#,
        r#""id" bigserial PRIMARY KEY"#
    );
    changed_after!(
        V5_0,
        V5_1,
        |s| s.create_table("books", |t| {
            t.references("author_id", "authors");
        }),
        r#""author_id" integer"#,
        r#""author_id" bigint"#
    );
    for add in [
        (|s| {
            s.add_reference("books", "author_id", "authors");
        }) as fn(&mut Schema),
        |s| {
            s.change_table("books", |t| {
                t.references("author_id", "authors");
            });
        },
    ] {
        ADD.set(add);
        changed_after!(
            V5_0,
            V5_1,
            |s| ADD.get()(s),
            r#"ADD COLUMN "author_id" integer"#,
            r#"ADD COLUMN "author_id" bigint"#
        );
    }
    changed_after!(
        V5_0,
        V5_1,
        |s| s.create_table("books", |t| {
            t.uuid_id();
        }),
        r#""id" uuid DEFAULT (uuid_generate_v4()) NOT NULL"#,
        r#""id" uuid NOT NULL PRIMARY KEY"#
    );
}

thread_local! {
    static ADD: std::cell::Cell<fn(&mut Schema)> = const { std::cell::Cell::new(|_| {}) };
}

/// A reference has had an index of its own since 5.0.
#[tokio::test]
async fn a_reference_had_no_index_in_4_2() {
    for add in [
        (|s| {
            s.add_reference("books", "author_id", "authors");
        }) as fn(&mut Schema),
        |s| {
            s.create_table("books", |t| {
                t.references("author_id", "authors");
            });
        },
    ] {
        ADD.set(add);
        let old = plan(|s| {
            s.compat(Compat::V4_2);
            ADD.get()(s);
        })
        .await;
        let next = plan(|s| {
            s.compat(Compat::V5_0);
            ADD.get()(s);
        })
        .await;
        assert!(!old.contains("CREATE INDEX"), "{old}");
        assert!(next.contains("CREATE INDEX"), "{next}");
    }
    let removed = plan(|s| {
        s.compat(Compat::V4_2);
        s.remove_reference("books", "author_id", "authors");
    });
    // Whatever index it has goes with the column (`at_4_2_a_reference_goes_with_or_without_an_index`).
    let removed = removed.await;
    assert_eq!(removed, r#"ALTER TABLE "books" DROP COLUMN "author_id""#);
}

/// `timestamp` had no digits up to 6.1.
#[tokio::test]
async fn a_timestamp_had_no_digits_up_to_6_1() {
    changed_after!(
        V6_1,
        V7_0,
        |s| {
            s.datetime_type(DatetimeType::Timestamp);
            s.add_column("books", "sold_at", |c| {
                c.datetime();
            });
        },
        r#""sold_at" timestamp NOT NULL"#,
        r#""sold_at" timestamp(6) NOT NULL"#
    );
}

/// The name made for an index over too many columns was refused up to 7.0, and is shortened since.
#[tokio::test]
async fn a_long_index_name_is_shortened_since_7_1() {
    fn long(s: &mut Schema) {
        let columns = [
            "a_column_of_thirty_bytes_or_so",
            "another_of_thirty_bytes_or_so",
        ];
        s.add_index("books", columns);
    }
    let old = Migrations::new().add(
        1,
        "one",
        F(|s| {
            s.compat(Compat::V7_0);
            long(s);
        }),
    );
    let refused = old.recorded(1, Direction::Up).unwrap_err().to_string();
    assert!(refused.contains("is too long (79 characters)"), "{refused}");
    let new = plan(|s| {
        s.compat(Compat::V7_1);
        long(s);
    });
    let new = new.await;
    assert!(
        new.contains(r#""idx_on_a_column_of_thirty_bytes_or_so_another_"#),
        "{new}"
    );
}

/// A column defined twice replaced the first one up to 5.2; since then it is refused.
#[tokio::test]
async fn a_column_could_be_defined_twice_up_to_5_2() {
    fn twice(s: &mut Schema) {
        s.create_table("books", |t| {
            t.integer("a");
            t.integer("b");
            t.string("a");
        });
    }
    let made = plan(|s| {
        s.compat(Compat::V5_2);
        twice(s);
    });
    let made = made.await;
    assert!(
        made.contains(r#"( "a" varchar NOT NULL, "b" integer NOT NULL )"#),
        "{made}"
    );
    let one = Migrations::new().add(
        1,
        "one",
        F(|s| {
            s.compat(Compat::V6_0);
            twice(s);
        }),
    );
    let refused = one.recorded(1, Direction::Up).unwrap_err().to_string();
    assert!(
        refused.contains("you can't define an already defined column"),
        "{refused}"
    );
}

/// `add_column :id, :primary_key` counted in four bytes up to 5.0.
#[tokio::test]
async fn an_added_key_was_an_integer_up_to_5_0() {
    changed_after!(
        V5_0,
        V5_1,
        |s| s.change_table("books", |t| _ = t.bigserial("id").primary_key()),
        r#""id" serial NOT NULL PRIMARY KEY"#,
        r#""id" bigserial NOT NULL PRIMARY KEY"#
    );
}

/// `deferrable` meant a check at once, that can be put off, up to 7.0; since then one at commit.
#[tokio::test]
async fn a_deferrable_key_was_checked_at_once_up_to_7_0() {
    for add in [
        (|s| s.change_table("books", |t| _ = t.foreign_key("authors").deferrable()))
            as fn(&mut Schema),
        |s| {
            s.revert(|s| {
                s.change_table("books", |t| {
                    _ = t
                        .remove_foreign_key("authors")
                        .column("author_id")
                        .deferrable();
                });
            });
        },
        |s| s.revert(|s| _ = s.remove_foreign_key("books", "authors").deferrable()),
    ] {
        ADD.set(add);
        changed_after!(
            V7_0,
            V7_1,
            |s| ADD.get()(s),
            "DEFERRABLE INITIALLY IMMEDIATE",
            "DEFERRABLE INITIALLY DEFERRED"
        );
    }
}

/// So is an index made with its table.
#[tokio::test]
async fn a_long_index_name_of_a_new_table_is_shortened_since_7_1() {
    fn long(s: &mut Schema) {
        s.create_table("books", |t| {
            t.integer("a_column_of_thirty_bytes_or_so");
            t.integer("another_of_thirty_bytes_or_so");
            t.index([
                "a_column_of_thirty_bytes_or_so",
                "another_of_thirty_bytes_or_so",
            ]);
        });
    }
    let new = plan(long).await;
    assert!(
        new.contains(r#""idx_on_a_column_of_thirty_bytes_or_so_another_"#),
        "{new}"
    );
}

/// Rails' `ActiveRecord::Schema[8.1]`: the dump names the release, so another release still reads it with those defaults.
#[tokio::test]
async fn a_dump_names_the_release_it_is_written_for() {
    for db in dbs("own_mg_release").await {
        run(&db, "CREATE TABLE named (id bigint PRIMARY KEY)").await;
        let dump = db.dump_schema(&DumpOptions::new()).await.unwrap().render();
        let body = dump.split_once("schema(s: &mut Schema) {\n").unwrap().1;
        assert!(body.starts_with("    s.compat(Compat::V8_1);\n"), "{dump}");
        assert_eq!(Compat::find("8.1").unwrap(), Compat::V8_1);
        assert_eq!(Compat::default(), Compat::Current);
    }
}
