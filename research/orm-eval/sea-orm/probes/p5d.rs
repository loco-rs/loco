// Probe p5d: read relations without loading them (dense entities, Entity Loader)
#![allow(unused)]
use sea_orm::{entity::prelude::*, ActiveValue::Set, QueryFilter};
use seaorm_bench::models::{_entities::prelude::*, posts, users};
use seaorm_bench::scenario as s;

#[tokio::main]
async fn main() -> Result<(), DbErr> {
    let db = seaorm_bench::connect(concat!(env!("CARGO_MANIFEST_DIR"), "/data/probe_p5d.db")).await?;
    s::migrate(&db).await?;
    s::seed(&db).await?;
    let _ = (Set(0), users::Column::Id);
    use seaorm_bench::dense;
    use sea_orm::EntityLoaderTrait;
    let p = dense::posts::Entity::load().filter_by_id(1).one(&db).await?.unwrap();
    println!("p5d post.user (not loaded): {:?}", p.user);
    println!("p5d post.user.as_ref(): {:?}", p.user.as_ref().map(|u| u.email.clone()));
    let u = dense::users::Entity::load().filter_by_id(1).one(&db).await?.unwrap();
    println!("p5d user.posts (not loaded): {:?} is_loaded={}", u.posts, u.posts.is_loaded());
    println!("p5d user.posts.len() = {}", u.posts.len());
    Ok(())
}
