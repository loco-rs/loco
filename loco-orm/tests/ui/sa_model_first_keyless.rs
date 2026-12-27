// `Model::first` (`Edge.first`) is the same unordered read.

use loco_orm::prelude::*;

#[model(table_name = "sa_edges", primary_key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Edge::first().on(db).await;
}

fn main() {}
