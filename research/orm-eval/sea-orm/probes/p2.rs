// Probe p2: filter on a column that does not exist on posts
#![allow(unused)]
use sea_orm::{entity::prelude::*, ActiveValue::Set, QueryFilter};
use seaorm_bench::models::{_entities::prelude::*, posts, users};
use seaorm_bench::scenario as s;

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = seaorm_bench::connect(concat!(env!("CARGO_MANIFEST_DIR"), "/data/probe_p2.db")).await?;
    s::migrate(&db).await?;
    s::seed(&db).await?;
    let _ = (Set(0), users::Column::Id);
    let r = Posts::find().filter(posts::Column::Subject.eq("x")).all(&db).await;
    println!("p2 result: {:?}", r.map(|v| v.len()));
    Ok(())
}
