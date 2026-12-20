//! Unit D262 (guide §144): write-SQL features. SQL snapshots per dialect (no database
//! needed) and behaviour on SQLite always and Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use common::dbs;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect};

#[model(table_name = "d262_nums")]
pub struct Num {
    pub id: Id<Num>,
    pub name: String,
}

async fn nums(db: &Db) -> Num {
    raw::execute("DROP TABLE IF EXISTS d262_nums")
        .run()
        .on(db)
        .await
        .unwrap();
    let ddl = match db.dialect() {
        Dialect::Sqlite => {
            "CREATE TABLE d262_nums (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"
        }
        _ => "CREATE TABLE d262_nums (id bigserial PRIMARY KEY, name text NOT NULL)",
    };
    raw::execute(ddl).run().on(db).await.unwrap();
    let mut last = None;
    for name in ["a", "b", "c"] {
        last = Some(
            Num::new()
                .set(Num::name, name)
                .create()
                .on(db)
                .await
                .unwrap(),
        );
    }
    last.unwrap()
}

// -- 1. statements past the driver's variable limit (in-list-bind-limit) ----------------------

/// The driver's limit for `dialect`.
fn limit(dialect: Dialect) -> usize {
    if dialect == Dialect::Postgres {
        65_535
    } else {
        32_766
    }
}

#[allow(
    clippy::cast_possible_wrap,
    reason = "the test values are small and in range"
)]
#[tokio::test]
async fn long_in_list_is_written_as_literals() {
    for db in dbs("d262_in_list").await {
        nums(&db).await;
        let n = limit(db.dialect()) + 4_000;
        let ids = move || (1..=n as i64).map(Id::<Num>::new);
        assert_eq!(
            Num::filter(Num::id.in_list(ids()))
                .count()
                .on(&db)
                .await
                .unwrap(),
            3
        );
        assert_eq!(
            Num::filter(Num::id.not_in_list(ids()))
                .count()
                .on(&db)
                .await
                .unwrap(),
            0
        );
        // A short list still binds.
        let short = Num::filter(Num::id.in_list(ids().take(2)))
            .to_sql(db.dialect())
            .unwrap();
        assert!(
            short.contains("IN (") && !short.contains("IN (1, 2)"),
            "{short}"
        );
        let long = Num::filter(Num::id.in_list(ids()))
            .to_sql(db.dialect())
            .unwrap();
        assert!(
            long.contains("IN (1, 2, 3, 4"),
            "{}",
            &long[..120.min(long.len())]
        );
        // `NOT IN` is written as literals too.
        let not_in = Num::filter(Num::id.not_in_list(ids()))
            .to_sql(db.dialect())
            .unwrap();
        assert!(
            not_in.contains("NOT IN (1, 2, 3, 4"),
            "{}",
            &not_in[..120.min(not_in.len())]
        );
    }
}

#[allow(
    clippy::cast_possible_wrap,
    reason = "the test values are small and in range"
)]
#[tokio::test]
async fn the_whole_statement_is_counted() {
    for db in dbs("d262_in_list_mixed").await {
        nums(&db).await;
        let limit = limit(db.dialect());
        // Two lists that are each under the limit but bind more together.
        let each = limit * 6 / 10;
        let a = move || (1..=each as i64).map(Id::<Num>::new);
        let both = Num::filter(Num::id.in_list(a()) & Num::id.in_list(a()));
        assert_eq!(both.count().on(&db).await.unwrap(), 3);
        // One list exactly at the limit plus another bind: over the limit together.
        let at = move || (1..=limit as i64).map(Id::<Num>::new);
        let mixed = Num::filter(Num::id.in_list(at()) & Num::name.eq("a"));
        assert_eq!(mixed.count().on(&db).await.unwrap(), 1);
    }
}

#[tokio::test]
async fn text_literals_are_quoted() {
    for db in dbs("d262_in_list_text").await {
        nums(&db).await;
        Num::new()
            .set(Num::name, "o'brien")
            .create()
            .on(&db)
            .await
            .unwrap();
        let n = limit(db.dialect()) + 10;
        let names = move || {
            std::iter::once("o'brien".to_owned()).chain((0..n).map(|i| format!("missing {i}")))
        };
        let found = Num::filter(Num::name.in_list(names()))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "o'brien");
        let sql = Num::filter(Num::name.in_list(names()))
            .to_sql(db.dialect())
            .unwrap();
        assert!(
            sql.contains("IN ('o''brien', 'missing 0'"),
            "{}",
            &sql[..160.min(sql.len())]
        );
    }
}

// -- 2. an unbounded decimal column (unconstrained-numeric-column) ------------------------

#[tokio::test]
async fn unbounded_decimal_column_declares_numeric() {
    use loco_orm::migrate::prelude::*;
    use loco_orm::migrate::{Direction, Migrations, Migrator};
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
            ("\"value_of_e\" decimal", "\"bank_balance\" decimal(10,2)")
        };
        assert!(
            plan.contains(sql_unbounded) && plan.contains(sql_bounded),
            "{plan}"
        );
    }
}

// -- 3. `belongs_to(touch)` inside a savepoint block is queued (touch-later) -----------------

#[model(table_name = "d262_boards")]
pub struct Board {
    pub id: Id<Board>,
    pub pinned_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

#[model(table_name = "d262_pins")]
#[belongs_to(board: Board, foreign_key = board_id, touch = pinned_at)]
pub struct Pin {
    pub id: Id<Pin>,
    pub board_id: Option<Id<Board>>,
}

#[model(table_name = "d262_cards")]
#[belongs_to(board: Board, foreign_key = board_id, touch)]
pub struct Card {
    pub id: Id<Card>,
    pub board_id: Option<Id<Board>>,
}

#[tokio::test]
async fn parent_touches_in_a_transaction_are_one_update() {
    use std::sync::{Arc, Mutex};
    for db in dbs("d262_touch_later").await {
        let (pk, ts) = match db.dialect() {
            Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT"),
            _ => ("bigserial PRIMARY KEY", "timestamp"),
        };
        for ddl in [
            "DROP TABLE IF EXISTS d262_cards".to_owned(),
            "DROP TABLE IF EXISTS d262_pins".to_owned(),
            "DROP TABLE IF EXISTS d262_boards".to_owned(),
            format!("CREATE TABLE d262_boards (id {pk}, pinned_at {ts}, updated_at {ts} NOT NULL)"),
            format!("CREATE TABLE d262_cards (id {pk}, board_id bigint)"),
            format!("CREATE TABLE d262_pins (id {pk}, board_id bigint)"),
        ] {
            raw::execute(&ddl).run().on(&db).await.unwrap();
        }
        let board = Board::new().create().on(&db).await.unwrap();
        let one = Card::new()
            .set(Card::board_id, board.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        let two = Card::new()
            .set(Card::board_id, board.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        let pin = Pin::new()
            .set(Pin::board_id, board.id)
            .create()
            .on(&db)
            .await
            .unwrap();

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

        // `Db::transaction`: both touches wait for the commit and one `UPDATE` covers them.
        db.transaction(async |tx| {
            one.touch().on(tx).await?;
            two.touch().on(tx).await?;
            assert_eq!(board_updates(), 0, "queued, not sent");
            Ok::<_, loco_orm::Error>(())
        })
        .await
        .unwrap();
        assert_eq!(board_updates(), 1, "one UPDATE for both touches");

        // A savepoint block inside a transaction: the same.
        let tx = db.begin().await.unwrap();
        let sp = tx.begin_savepoint().await.unwrap();
        one.touch().on(&sp).await.unwrap();
        two.touch().on(&sp).await.unwrap();
        sp.release().await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(board_updates(), 2);

        // Through a query cache over the transaction (wrapper executors forward the queue).
        db.transaction(async |tx| {
            tx.cached(async |cache| {
                one.touch().on(cache).await?;
                two.touch().on(cache).await?;
                Ok::<_, loco_orm::Error>(())
            })
            .await
        })
        .await
        .unwrap();
        assert_eq!(board_updates(), 3);

        // Touches that name different columns are one `UPDATE` with their union, stamped once.
        let before_union = board_updates();
        let last_sql = || {
            seen.lock()
                .unwrap()
                .iter()
                .rev()
                .find(|s| s.starts_with("UPDATE \"d262_boards\""))
                .cloned()
                .unwrap()
        };
        db.transaction(async |tx| {
            one.touch().on(tx).await?;
            pin.touch().on(tx).await?;
            Ok::<_, loco_orm::Error>(())
        })
        .await
        .unwrap();
        assert_eq!(
            board_updates(),
            before_union + 1,
            "one UPDATE for both columns"
        );
        let sql = last_sql();
        assert!(
            sql.contains("\"pinned_at\"") && sql.contains("\"updated_at\""),
            "{sql}"
        );

        // A parent deleted in the transaction is not touched at its end.
        let before_destroy = board_updates();
        let doomed = Board::new().create().on(&db).await.unwrap();
        let child = Card::new()
            .set(Card::board_id, doomed.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        let before_destroy = before_destroy.max(board_updates());
        db.transaction(async |tx| {
            child.touch().on(tx).await?;
            doomed.clone().destroy().on(tx).await?;
            Ok::<_, loco_orm::Error>(())
        })
        .await
        .unwrap();
        assert_eq!(
            board_updates(),
            before_destroy,
            "no UPDATE of a deleted parent"
        );

        // Without a transaction each touch is its own `UPDATE`.
        let before_plain = board_updates();
        one.touch().on(&db).await.unwrap();
        two.touch().on(&db).await.unwrap();
        assert_eq!(board_updates(), before_plain + 2);
    }
}

// -- 6. a relation with `touch` and `counter_cache` is one `UPDATE` (counter-touch-merge) ----

#[model(table_name = "d262_ct_topics")]
pub struct CtTopic {
    pub id: Id<CtTopic>,
    #[column(default)]
    pub replies_count: i32,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[lock_version]
    pub lock_version: i32,
}

#[model(table_name = "d262_ct_replies")]
#[belongs_to(topic: CtTopic, foreign_key = topic_id, counter_cache = replies_count, touch)]
pub struct CtReply {
    pub id: Id<CtReply>,
    pub topic_id: Option<Id<CtTopic>>,
}

#[tokio::test]
async fn counter_and_touch_are_one_update() {
    use std::sync::{Arc, Mutex};
    for db in dbs("d262_counter_touch").await {
        let (pk, ts) = match db.dialect() {
            Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT"),
            _ => ("bigserial PRIMARY KEY", "timestamp"),
        };
        for ddl in [
            "DROP TABLE IF EXISTS d262_ct_replies".to_owned(),
            "DROP TABLE IF EXISTS d262_ct_topics".to_owned(),
            format!(
                "CREATE TABLE d262_ct_topics (id {pk}, replies_count integer NOT NULL DEFAULT 0, \
                 updated_at {ts} NOT NULL, lock_version integer NOT NULL DEFAULT 0)"
            ),
            format!("CREATE TABLE d262_ct_replies (id {pk}, topic_id bigint)"),
        ] {
            raw::execute(&ddl).run().on(&db).await.unwrap();
        }
        let a = CtTopic::new().create().on(&db).await.unwrap();
        let b = CtTopic::new().create().on(&db).await.unwrap();

        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
        // The `UPDATE`s of topics since the last call.
        let updates = || {
            std::mem::take(&mut *seen.lock().unwrap())
                .into_iter()
                .filter(|s| s.starts_with("UPDATE \"d262_ct_topics\""))
                .collect::<Vec<_>>()
        };
        let state = |id| {
            let db = &db;
            async move {
                let t = CtTopic::find(id).on(db).await.unwrap();
                (t.replies_count, t.lock_version)
            }
        };

        // Create: one `UPDATE` carries the counter, the stamp and the lock bump.
        let reply = CtReply::new()
            .set(CtReply::topic_id, a.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        let sent = updates();
        assert_eq!(sent.len(), 1, "{sent:?}");
        for part in ["replies_count", "updated_at", "lock_version"] {
            assert!(sent[0].contains(part), "{part} in {}", sent[0]);
        }
        assert_eq!(state(a.id).await, (1, 1));

        // An update that moves no counter touches alone (lock bumped once, no count).
        reply.touch().on(&db).await.unwrap();
        let sent = updates();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(!sent[0].contains("replies_count"), "{}", sent[0]);
        assert_eq!(state(a.id).await, (1, 2));

        // Moving the reference counts and stamps both parents, one `UPDATE` each.
        let moved = reply
            .change()
            .set(CtReply::topic_id, b.id)
            .update()
            .on(&db)
            .await
            .unwrap();
        let sent = updates();
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert!(
            sent.iter()
                .all(|s| s.contains("updated_at") && s.contains("replies_count")),
            "{sent:?}"
        );
        assert_eq!(state(a.id).await, (0, 3));
        assert_eq!(state(b.id).await, (1, 1));

        // Delete: one `UPDATE`.
        moved.destroy().on(&db).await.unwrap();
        let sent = updates();
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(
            sent[0].contains("updated_at") && sent[0].contains("replies_count"),
            "{}",
            sent[0]
        );
        assert_eq!(state(b.id).await, (0, 2));
    }
}
