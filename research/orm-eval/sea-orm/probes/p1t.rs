// Probe p1 (typed variant): 2.0 typed `COLUMN` constant (dense entity), votes vs a string
#![allow(unused)]
use sea_orm::entity::prelude::*;
use seaorm_bench::dense;
fn main() {
    let _ = dense::posts::Entity::find().filter(dense::posts::COLUMN.votes.gt("10"));
}
