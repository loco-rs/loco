// `first(2)` / `last(2)` / `second` need an order too.

use loco_orm::prelude::*;

#[model(table_name = "sa_edges", primary_key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Edge::query().first_n(2).on(db).await;
}

fn main() {}
