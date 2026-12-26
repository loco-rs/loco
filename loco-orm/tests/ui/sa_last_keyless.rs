// finder_test.rb `test_last_without_order_columns`: `Edge.all.last` has nothing to read backwards.

use loco_orm::prelude::*;

#[model(table_name = "sa_edges", primary_key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Edge::query().last().on(db).await;
}

fn main() {}
