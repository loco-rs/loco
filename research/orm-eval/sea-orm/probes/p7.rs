// Probe p7: compare published_at with an integer
#![allow(unused)]
use sea_orm::{entity::prelude::*, ActiveValue::Set, QueryFilter};
use seaorm_bench::models::{_entities::prelude::*, posts, users};
use seaorm_bench::scenario as s;

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = seaorm_bench::connect(concat!(env!("CARGO_MANIFEST_DIR"), "/data/probe_p7.db")).await?;
    s::migrate(&db).await?;
    s::seed(&db).await?;
    let _ = (Set(0), users::Column::Id);
    let r = Posts::find().filter(posts::Column::PublishedAt.gt(5)).all(&db).await;
    println!("p7 result: {:?}", r.map(|v| v.into_iter().map(|p| p.title).collect::<Vec<_>>()));
    Ok(())
}
