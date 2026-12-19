// finder_test.rb `test_first_without_order_columns`: `Edge.all.first` raises
// `MissingRequiredOrderError` ("Relation has no order values"): `Edge` has no primary key,
// no implicit order column and no query constraints. `Edge` is not `Ordered`, so the
// unordered `first` does not compile; `first_in_order(order, db)` names the order (D220).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::f1::Edge;

async fn probe(db: &Db) {
    let _ = Edge::query().first().on(db).await;
}

fn main() {}
