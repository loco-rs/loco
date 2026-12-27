// Probe p3 (typed variant): filter dense posts with dense users' typed COLUMN, no join
#![allow(unused)]
use sea_orm::entity::prelude::*;
use seaorm_bench::dense;
fn main() {
    let _ = dense::posts::Entity::find().filter(dense::users::COLUMN.email.eq("bob@x.test"));
}
