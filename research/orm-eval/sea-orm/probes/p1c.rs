// Does the compact (Loco-generated) entity get the typed `COLUMN` constant too?
#![allow(unused)]
use sea_orm::entity::prelude::*;
use seaorm_bench::models::posts;
fn main() {
    let _ = posts::Entity::find().filter(seaorm_bench::models::_entities::posts::COLUMN.votes.gt(10));
}
