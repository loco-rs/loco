//! Rails `calculate` keeps a limit and an offset on the statement, where they bound the single
//! aggregate row (unit XB, D1921): `limit(0)` and any offset leave no row, a larger limit all rows
//! (`calculations.rb` `execute_simple_calculation`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xb_agg_items")]
pub struct AggItem {
    pub id: Id<AggItem>,
    pub grp: i32,
}

async fn run(url: &str) {
    let db = Db::connect(url).await.unwrap();
    raw::execute("drop table if exists xb_agg_items")
        .run()
        .on(&db)
        .await
        .unwrap();
    let pk = if url.starts_with("postgres") {
        "serial primary key"
    } else {
        "integer primary key"
    };
    raw::execute(&format!(
        "create table xb_agg_items (id {pk}, grp integer not null)"
    ))
    .run()
    .on(&db)
    .await
    .unwrap();
    raw::execute("insert into xb_agg_items (grp) values (1), (2), (3)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let q = AggItem::query;
    assert_eq!(
        q().limit(2).sum(AggItem::grp).on(&db).await.unwrap(),
        Some(6),
        "a limit above zero keeps every row"
    );
    assert_eq!(
        q().limit(0).sum(AggItem::grp).on(&db).await.unwrap(),
        Some(0),
        "Rails sums no row to zero"
    );
    assert_eq!(
        q().offset(1).sum(AggItem::grp).on(&db).await.unwrap(),
        Some(0)
    );
    assert_eq!(
        q().offset(0).maximum(AggItem::grp).on(&db).await.unwrap(),
        Some(3)
    );
    assert_eq!(
        q().limit(0).average(AggItem::grp).on(&db).await.unwrap(),
        None
    );
    assert_eq!(
        q().limit(1).minimum(AggItem::grp).on(&db).await.unwrap(),
        Some(1)
    );
    raw::execute("drop table xb_agg_items")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn sqlite() {
    run("sqlite::memory:").await;
}

#[tokio::test]
async fn postgres() {
    if let Ok(url) = crate::common::pg_url() {
        run(&url).await;
    }
}
