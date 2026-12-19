// finder_test.rb `test_last_without_order_columns`: `Edge.all.last` raises
// `MissingRequiredOrderError`; there is no order to read backwards. Not `Ordered`: it does
// not compile (D220).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::f1::Edge;

async fn probe(db: &Db) {
    let _ = Edge::query().last().on(db).await;
}

fn main() {}
