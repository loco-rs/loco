// `Cte::from(select)` makes the table, so no column constant can have that name.
use loco_orm::prelude::*;

#[cte]
pub struct Hop {
    pub from: i64,
    pub to: i64,
}

fn main() {}
