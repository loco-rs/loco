// Probe p7 (typed variant): 2.0 typed `COLUMN` constant (dense entity), published_at vs an integer
#![allow(unused)]
use sea_orm::entity::prelude::*;
use seaorm_bench::dense;
fn main() {
    let _ = dense::posts::Entity::find().filter(dense::posts::COLUMN.published_at.gt(5));
}
