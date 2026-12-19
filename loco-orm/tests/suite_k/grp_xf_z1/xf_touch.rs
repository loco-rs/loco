//! Unit XF (corpus app `touch`, D1874): a `no_touching` guard holds inside the transaction a write
//! opens on the pool for its own parent touches (Rails' `no_touching` is class state), and repeated
//! `touch_later`s are one `UPDATE` with the union of their columns, followed by the parents'.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::common;

use std::sync::{Arc, Mutex};

use common::dbs;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect};

#[model(table_name = "xft_owners")]
pub struct Owner {
    pub id: Id<Owner>,
    pub updated_at: Timestamp,
}

#[model(table_name = "xft_boards")]
#[belongs_to(owner: Owner, touch)]
pub struct Board {
    pub id: Id<Board>,
    pub owner_id: Id<Owner>,
    pub seen_at: Option<Timestamp>,
    pub updated_at: Timestamp,
}

#[model(table_name = "xft_cards")]
#[belongs_to(board: Board, touch)]
pub struct Card {
    pub id: Id<Card>,
    pub board_id: Id<Board>,
    pub updated_at: Timestamp,
}

async fn schema(db: &Db) {
    let (pk, ts) = match db.dialect() {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT"),
        _ => ("bigserial PRIMARY KEY", "timestamptz"),
    };
    for t in ["xft_cards", "xft_boards", "xft_owners"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
    for ddl in [
        format!("CREATE TABLE xft_owners (id {pk}, updated_at {ts} NOT NULL)"),
        format!("CREATE TABLE xft_boards (id {pk}, owner_id bigint NOT NULL, seen_at {ts}, updated_at {ts} NOT NULL)"),
        format!("CREATE TABLE xft_cards (id {pk}, board_id bigint NOT NULL, updated_at {ts} NOT NULL)"),
    ] {
        raw::execute(&ddl).run().on(db).await.unwrap();
    }
}

fn updates(seen: &Arc<Mutex<Vec<String>>>, table: &str) -> usize {
    let prefix = format!("UPDATE \"{table}\"");
    seen.lock()
        .unwrap()
        .iter()
        .filter(|s| s.starts_with(&prefix))
        .count()
}

/// `Board.no_touching { Card.create }` and `ActiveRecord::Base.no_touching { .. }` touch nothing:
/// the create runs its parent touches in a transaction it opens on the pool, which keeps the guard.
#[tokio::test]
async fn no_touching_holds_inside_the_transaction_a_write_opens() {
    for db in dbs("xf_touch_guard").await {
        schema(&db).await;
        let owner = Owner::new().create().on(&db).await.unwrap();
        let board = Board::new()
            .set(Board::owner_id, owner.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));

        let guarded = db.no_touching::<Board>();
        Card::new()
            .set(Card::board_id, board.id)
            .create()
            .on(&guarded)
            .await
            .unwrap();
        assert_eq!(updates(&seen, "xft_boards"), 0, "the model guard holds");
        assert_eq!(updates(&seen, "xft_owners"), 0, "no touch, so no cascade");

        let all = db.no_touching_all();
        Card::new()
            .set(Card::board_id, board.id)
            .create()
            .on(&all)
            .await
            .unwrap();
        assert_eq!(updates(&seen, "xft_boards"), 0, "the global guard holds");

        // Without the guard the same create touches both levels.
        Card::new()
            .set(Card::board_id, board.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(updates(&seen, "xft_boards"), 1);
        assert_eq!(updates(&seen, "xft_owners"), 1);
    }
}

/// Repeated `touch_later`s in a transaction: one `UPDATE` of the union of the columns, then the
/// parent's, sent at the commit (Rails ORs `@_defer_touch_attrs` and touches the parents).
#[tokio::test]
async fn repeated_touch_laters_are_one_update_and_touch_the_parents() {
    for db in dbs("xf_touch_later").await {
        schema(&db).await;
        let owner = Owner::new().create().on(&db).await.unwrap();
        let board = Board::new()
            .set(Board::owner_id, owner.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        let seen = Arc::new(Mutex::new(Vec::<String>::new()));
        let sink = Arc::clone(&seen);
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));

        db.transaction(async |tx| {
            board.touch_later().on(tx).await?;
            board.touch_columns_later(Board::seen_at).on(tx).await?;
            board.touch_later().on(tx).await?;
            assert_eq!(updates(&seen, "xft_boards"), 0, "queued, not sent");
            Ok::<_, loco_orm::Error>(())
        })
        .await
        .unwrap();
        assert_eq!(
            updates(&seen, "xft_boards"),
            1,
            "one UPDATE for the three asks"
        );
        assert_eq!(
            updates(&seen, "xft_owners"),
            1,
            "the parent is touched behind it"
        );
        let stored = board.reload().on(&db).await.unwrap();
        assert!(
            stored.seen_at.is_some(),
            "the column named by the second ask is stamped"
        );
        let order: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|s| s.starts_with("UPDATE"))
            .map(|s| s.split('"').nth(1).unwrap().to_owned())
            .collect();
        assert_eq!(order, ["xft_boards", "xft_owners"]);
    }
}
