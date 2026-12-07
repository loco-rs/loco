// `first(2)` / `last(2)` / `second` need an order too.

use loco_orm::prelude::*;

#[model(table = "sa_edges", key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Edge::query().first_n(2, db).await;
}

fn main() {}
