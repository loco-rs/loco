// finder_test.rb `test_last_without_order_columns`: `Edge.all.last` has nothing to read backwards.

use loco_orm::prelude::*;

#[model(table = "sa_edges", key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Edge::query().last(db).await;
}

fn main() {}
