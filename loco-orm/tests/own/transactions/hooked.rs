//! What a hook wrote before it stopped the write, inside an open transaction: Rails' `save` and `destroy` join
//! the transaction and undo nothing, unless it is a test's own, which nothing joins.

use loco_orm::prelude::*;
use loco_orm::{Db, Error, Op, Primary, TxOptions};

use super::{count, dbs};

/// A row whose hooks write another row, then fail when the title says so.
#[model(table_name = "rows_of", callbacks)]
pub struct Logged {
    pub id: Id<Logged>,
    pub title: String,
}

#[model(table_name = "rows_of")]
pub struct Line {
    pub id: Id<Line>,
    pub title: String,
}

async fn line(db: &impl Primary) -> Result<()> {
    Line::new().set(Line::title, "line").create().on(db).await?;
    Ok(())
}

impl Callbacks for Logged {
    async fn before_save_in<E: Primary>(row: &mut Draft<'_, Self>, op: Op, db: &E) -> Result<()> {
        if row.get(Logged::title).as_deref() == Some("stop") {
            line(db).await?;
            return Err(Error::aborted::<Self>(op));
        }
        Ok(())
    }
    async fn before_destroy_in<E: Primary>(&self, db: &E) -> Result<()> {
        line(db).await?;
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

/// The rows each stopped write leaves in a transaction begun with `joinable`: create, update, destroy.
async fn left(db: &Db, joinable: bool) -> [i64; 3] {
    let mut out = [0; 3];
    for (at, left) in out.iter_mut().enumerate() {
        let row = Logged::new()
            .set(Logged::title, "row")
            .create()
            .on(db)
            .await
            .unwrap();
        let before = count(db, "rows_of").await;
        let tx = db
            .begin_with(TxOptions::new().joinable(joinable))
            .await
            .unwrap();
        let stopped = match at {
            0 => Logged::new()
                .set(Logged::title, "stop")
                .create()
                .on(&tx)
                .await
                .err(),
            1 => row
                .change()
                .set(Logged::title, "stop")
                .update()
                .on(&tx)
                .await
                .err(),
            _ => row.destroy().on(&tx).await.err(),
        };
        assert!(stopped.is_some(), "{at}");
        tx.commit().await.unwrap();
        *left = count(db, "rows_of").await - before;
    }
    out
}

#[tokio::test]
async fn what_a_hook_wrote_stays_in_the_transaction_the_write_joins() {
    for db in dbs("own_hooked").await {
        assert_eq!(left(&db, true).await, [1, 1, 1], "{:?}", db.dialect());
    }
}

#[tokio::test]
async fn what_a_hook_wrote_goes_back_with_a_write_that_joins_nothing() {
    for db in dbs("own_hooked_alone").await {
        assert_eq!(left(&db, false).await, [0, 0, 0], "{:?}", db.dialect());
    }
}
