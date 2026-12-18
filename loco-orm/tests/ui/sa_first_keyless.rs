// finder_test.rb `test_first_without_order_columns`: Rails raises `MissingRequiredOrderError`
// for `Edge.all.first` (no key, no implicit order column). The model is not `Ordered`.

use loco_orm::prelude::*;

#[model(table_name = "sa_edges", primary_key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Edge::query().first().on(db).await;
}

fn main() {}
