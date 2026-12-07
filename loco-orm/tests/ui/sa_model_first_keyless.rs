// `Model::first` (`Edge.first`) is the same unordered read.

use loco_orm::prelude::*;

#[model(table = "sa_edges", key = none)]
pub struct Edge {
    pub source_id: i64,
    pub sink_id: i64,
}

#[allow(dead_code)]
async fn case(db: &Db) {
    let _ = Edge::first(db).await;
}

fn main() {}
