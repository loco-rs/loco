// Probe p5: read a post user relation without loading it (compact entities)
#![allow(unused)]
use sea_orm::{entity::prelude::*, ActiveValue::Set, QueryFilter};
use seaorm_bench::models::{_entities::prelude::*, posts, users};
use seaorm_bench::scenario as s;

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = seaorm_bench::connect(concat!(env!("CARGO_MANIFEST_DIR"), "/data/probe_p5.db")).await?;
    s::migrate(&db).await?;
    s::seed(&db).await?;
    let _ = (Set(0), users::Column::Id);
    let post = Posts::find_by_id(1).one(&db).await?.unwrap();
    // compact Model has no relation field; the only way is an explicit query:
    let u = post.find_related(Users).one(&db).await?;
    println!("p5 find_related: {:?}", u.map(|u| u.email));
    // field access does not exist:
    println!("p5 field: {:?}", post.user);
    Ok(())
}
