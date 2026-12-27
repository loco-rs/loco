// Probe p4: create a post without the required title
#![allow(unused)]
use sea_orm::{entity::prelude::*, ActiveValue::Set, QueryFilter};
use seaorm_bench::models::{_entities::prelude::*, posts, users};
use seaorm_bench::scenario as s;

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = seaorm_bench::connect(concat!(env!("CARGO_MANIFEST_DIR"), "/data/probe_p4.db")).await?;
    s::migrate(&db).await?;
    s::seed(&db).await?;
    let _ = (Set(0), users::Column::Id);
    let t = DateTimeWithTimeZone::parse_from_rfc3339("2026-01-01T00:00:00Z").unwrap();
    let r = posts::ActiveModel {
        user_id: Set(1),
        votes: Set(0),
        created_at: Set(t),
        updated_at: Set(t),
        ..Default::default()
    }
    .insert(&db)
    .await;
    println!("p4 result: {:?}", r.map(|p| p.id));
    Ok(())
}
