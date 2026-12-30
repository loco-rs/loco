//! The CHECK that keeps an enum: found again after SQL of the app's own ran, and dumped the same however it was made.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::DumpOptions;
use loco_orm::reflect::Reflect;
use loco_orm::Db;

use super::common::{dbs, pg, F};
use super::run;

fn moods() -> Migrations {
    Migrations::new().add(
        1,
        "people",
        F(|s| {
            s.create_enum("checked_mood", ["sad", "ok"]);
            s.create_table("people", |t| {
                t.id();
                t.string("name");
                t.enum_native("mood", "checked_mood");
            });
            s.add_index("people", ["mood"]).name("by_mood");
        }),
    )
}

async fn up(db: &Db, all: Migrations) {
    Migrator::new(db, all).up().await.unwrap();
}

/// SQL of the app's own on the table makes the migrator read it from the database.
#[tokio::test]
async fn an_enum_column_is_known_after_an_execute() {
    for db in dbs("own_mg_checked").await {
        let sql = moods().add(
            2,
            "sql",
            F(|s| {
                s.execute_with_down(
                    "CREATE INDEX by_name ON people (lower(name))",
                    "DROP INDEX by_name",
                );
            }),
        );
        let more = sql
            .add(
                3,
                "more",
                F(|s| {
                    s.add_enum_value("checked_mood", "happy");
                }),
            )
            .add(
                4,
                "renamed",
                F(|s| {
                    s.rename_index("people", "by_mood", "by_their_mood");
                }),
            );
        up(&db, more).await;
        run(
            &db,
            "INSERT INTO people (name, mood) VALUES ('Ann', 'happy')",
        )
        .await;
        let refused =
            loco_orm::raw::execute("INSERT INTO people (name, mood) VALUES ('Bob', 'odd')");
        assert!(refused.run().on(&db).await.is_err(), "{:?}", db.dialect());
        let indexes = db.schema().indexes("people").await.unwrap();
        let mut names: Vec<_> = indexes.iter().map(|i| i.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["by_name", "by_their_mood"], "{:?}", db.dialect());
    }
}

/// The check goes with the column's type, and what the table has besides stays.
#[tokio::test]
async fn an_enum_column_can_change_after_an_execute() {
    for db in dbs("own_mg_checked_change").await {
        let all = moods()
            .add(
                2,
                "sql",
                F(|s| {
                    s.add_column("people", "state", |c| {
                        c.enum_text(["on", "off"]).null();
                    });
                    s.add_check_constraint("people", "long_name", "length(name) > 1");
                    s.execute_with_down(
                        "CREATE INDEX by_name ON people (lower(name))",
                        "DROP INDEX by_name",
                    );
                }),
            )
            .add(
                3,
                "free",
                F(|s| {
                    s.change_column("people", "state", |c| {
                        c.string().null();
                    });
                    s.rename_index("people", "by_name", "by_lower_name");
                }),
            );
        up(&db, all).await;
        let dialect = db.dialect();
        // `ALTER COLUMN .. TYPE` keeps a check on PostgreSQL.
        let state = if dialect == loco_orm::Dialect::Sqlite {
            "else"
        } else {
            "on"
        };
        let sql = format!("INSERT INTO people (name, mood, state) VALUES ('Ann', 'ok', '{state}')");
        run(&db, &sql).await;
        for refused in [
            "INSERT INTO people (name, mood) VALUES ('Ann', 'odd')",
            "INSERT INTO people (name, mood) VALUES ('A', 'ok')",
        ] {
            let refused = loco_orm::raw::execute(refused).run().on(&db).await;
            assert!(refused.is_err(), "{dialect:?}");
        }
        let indexes = db.schema().indexes("people").await.unwrap();
        let mut names: Vec<_> = indexes.iter().map(|i| i.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["by_lower_name", "by_mood"], "{dialect:?}");
    }
}

/// What the migrations make and what loading the dump of it makes are dumped alike.
#[tokio::test]
async fn a_dump_is_the_same_after_a_load() {
    let Some(db) = pg("own_mg_checked_dump").await else {
        return;
    };
    run(
        &db,
        "CREATE DOMAIN side AS varchar(9) CHECK (VALUE IN ('left', 'right'))",
    )
    .await;
    up(
        &db,
        Migrations::new().add(
            1,
            "tickets",
            F(|s| {
                s.create_table("tickets", |t| {
                    t.id();
                    t.enum_text("state", ["on", "off"]);
                    t.string("kind").limit(9);
                    t.string("size");
                    t.check_constraint("kinds", "kind NOT IN ('a', 'it''s') OR size IN ('b')");
                });
                s.execute_with_down(
                    "CREATE INDEX busy ON tickets (kind) WHERE state IN ('on', 'off')",
                    "DROP INDEX busy",
                );
                s.execute_with_down(
                    "ALTER TABLE tickets ADD big boolean GENERATED ALWAYS AS (size IN ('l', 'xl')) STORED",
                    "ALTER TABLE tickets DROP big",
                );
                s.execute_with_down(
                    "CREATE VIEW open AS SELECT id FROM tickets WHERE size IN ('l', 'xl')",
                    "DROP VIEW open",
                );
            }),
        ),
    )
    .await;
    let read = "SELECT conname::text || ' ' || pg_get_constraintdef(oid, true) FROM pg_constraint \
                WHERE connamespace = current_schema()::regnamespace AND contype = 'c' \
                UNION ALL SELECT indexname::text || ' ' || indexdef FROM pg_indexes WHERE schemaname = current_schema() \
                UNION ALL SELECT viewname::text || ' ' || definition FROM pg_views WHERE schemaname = current_schema() \
                ORDER BY 1";
    let dumped = async || {
        let mut dump = db.dump_schema(&DumpOptions::new()).await.unwrap();
        // The extensions are those of the whole database, which other tests change meanwhile.
        dump.extensions.clear();
        dump.render()
    };
    let first = dumped().await;
    assert!(!first.contains("'::character varying"), "{first}");
    let printed = async || {
        let rows = loco_orm::raw::query::<(String,)>(read).all().on(&db).await;
        rows.unwrap()
    };
    let made = printed().await;
    // The checks, the predicate and the rest as the dump has them, made anew.
    let texts: Vec<String> = db
        .dump_schema(&DumpOptions::new())
        .await
        .unwrap()
        .tables
        .iter()
        .find(|t| t.name == "tickets")
        .unwrap()
        .checks
        .iter()
        .map(|c| format!("{}\u{0}{}", c.name.as_deref().unwrap(), c.expression))
        .collect();
    for text in &texts {
        let (name, sql) = text.split_once('\u{0}').unwrap();
        run(
            &db,
            &format!(
                "ALTER TABLE tickets DROP CONSTRAINT {name}, ADD CONSTRAINT {name} CHECK ({sql})"
            ),
        )
        .await;
    }
    assert_eq!(printed().await, made);
    assert_eq!(dumped().await, first);
}
