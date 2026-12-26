// Probe p6b: assign NULL to non-null title through the dynamic ActiveModelTrait::set API
#![allow(unused)]
use sea_orm::{entity::prelude::*, ActiveValue::Set, QueryFilter};
use seaorm_bench::models::{_entities::prelude::*, posts, users};
use seaorm_bench::scenario as s;

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = seaorm_bench::connect(concat!(env!("CARGO_MANIFEST_DIR"), "/data/probe_p6b.db")).await?;
    s::migrate(&db).await?;
    s::seed(&db).await?;
    let _ = (Set(0), users::Column::Id);
    let mut am: posts::ActiveModel = Posts::find_by_id(1).one(&db).await?.unwrap().into();
    am.set(posts::Column::Title, sea_orm::Value::String(None));
    let r = am.update(&db).await;
    println!("p6b result: {:?}", r.map(|p| p.title));
    Ok(())
}
