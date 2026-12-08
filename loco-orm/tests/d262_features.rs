//! Unit D262 (guide §144): write-SQL features. SQL snapshots per dialect (no database
//! needed) and behaviour on SQLite always and Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use common::dbs;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect};

#[model(table = "d262_nums")]
pub struct Num {
    pub id: Id<Num>,
    pub name: String,
}

async fn nums(db: &Db) -> Num {
    raw::execute("DROP TABLE IF EXISTS d262_nums").run(db).await.unwrap();
    let ddl = match db.dialect() {
        Dialect::Sqlite => "CREATE TABLE d262_nums (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
        _ => "CREATE TABLE d262_nums (id bigserial PRIMARY KEY, name text NOT NULL)",
    };
    raw::execute(ddl).run(db).await.unwrap();
    let mut last = None;
    for name in ["a", "b", "c"] {
        last = Some(Num::new().name(name).create(db).await.unwrap());
    }
    last.unwrap()
}

// -- 1. `IN` lists past the driver's variable limit (in-list-bind-limit) ------------------

#[tokio::test]
async fn long_in_list_is_written_as_literals() {
    for db in dbs("d262_in_list").await {
        nums(&db).await;
        // Past either driver's limit (SQLite 32766, PostgreSQL 65535 variables).
        let ids = || (1..=70_000_i64).map(Id::<Num>::new);
        assert_eq!(Num::filter(Num::id.in_list(ids())).count(&db).await.unwrap(), 3);
        assert_eq!(Num::filter(Num::id.not_in_list(ids())).count(&db).await.unwrap(), 0);
        // A short list still binds.
        let short = Num::filter(Num::id.in_list(ids().take(2))).to_sql(db.dialect()).unwrap();
        assert!(short.contains("IN (") && !short.contains("IN (1, 2)"), "{short}");
        let long = Num::filter(Num::id.in_list(ids())).to_sql(db.dialect()).unwrap();
        assert!(long.contains("IN (1, 2, 3, 4"), "{}", &long[..120.min(long.len())]);
    }
}

// -- 2. an unbounded decimal column (unconstrained-numeric-column) ------------------------

#[tokio::test]
async fn unbounded_decimal_column_declares_numeric() {
    use loco_orm::migrate::{Direction, Migrations, Migrator};
    use loco_orm::migrate::prelude::*;
    struct Big;
    impl Change for Big {
        fn change(&self, s: &mut Schema) {
            s.create_table("d262_big", |t| {
                t.decimal("bank_balance", 10, 2);
                t.decimal_unbounded("value_of_e");
            });
        }
    }
    for db in dbs("d262_unbounded").await {
        let plan = Migrator::new(&db, Migrations::new().add(1, "big", Big))
            .plan(Direction::Up, db.dialect())
            .unwrap()
            .join("\n");
        let (sql_unbounded, sql_bounded) = if db.dialect() == Dialect::Postgres {
            ("\"value_of_e\" numeric", "\"bank_balance\" numeric(10, 2)")
        } else {
            ("\"value_of_e\" decimal", "\"bank_balance\" decimal(10, 2)")
        };
        assert!(plan.contains(sql_unbounded) && plan.contains(sql_bounded), "{plan}");
    }
}

// -- 3. `belongs_to(touch)` inside a savepoint block is queued (touch-later) -----------------

#[model(table = "d262_boards")]
pub struct Board {
    pub id: Id<Board>,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[model(table = "d262_cards")]
#[belongs_to(board: Board, foreign_key = board_id, touch)]
pub struct Card {
    pub id: Id<Card>,
    pub board_id: Option<Id<Board>>,
}

#[tokio::test]
async fn parent_touches_in_a_block_are_one_update() {
    use std::sync::{Arc, Mutex};
    for db in dbs("d262_touch_later").await {
        let (pk, ts) = match db.dialect() {
            Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT"),
            _ => ("bigserial PRIMARY KEY", "timestamp"),
        };
        for ddl in [
            "DROP TABLE IF EXISTS d262_cards".to_owned(),
            "DROP TABLE IF EXISTS d262_boards".to_owned(),
            format!("CREATE TABLE d262_boards (id {pk}, updated_at {ts} NOT NULL)"),
            format!("CREATE TABLE d262_cards (id {pk}, board_id bigint)"),
        ] {
            raw::execute(&ddl).run(&db).await.unwrap();
        }
        let board = Board::new().create(&db).await.unwrap();
        let one = Card::new().board_id(board.id).create(&db).await.unwrap();
        let two = Card::new().board_id(board.id).create(&db).await.unwrap();

        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
        let board_updates = || {
            seen.lock()
                .unwrap()
                .iter()
                .filter(|s| s.starts_with("UPDATE \"d262_boards\""))
                .count()
        };

        // Inside a savepoint block both touches wait for the end of the transaction, and one
        // `UPDATE` covers them (Rails `touch_later`, flushed before the commit).
        let tx = db.begin().await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        one.touch(&sp).await.unwrap();
        two.touch(&sp).await.unwrap();
        sp.release().await.unwrap();
        assert_eq!(board_updates(), 0, "queued, not sent");
        tx.commit().await.unwrap();
        assert_eq!(board_updates(), 1, "one UPDATE for both touches");

        // Without a block each touch is its own `UPDATE`.
        let tx = db.begin().await.unwrap();
        one.touch(&tx).await.unwrap();
        two.touch(&tx).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(board_updates(), 3);
    }
}
