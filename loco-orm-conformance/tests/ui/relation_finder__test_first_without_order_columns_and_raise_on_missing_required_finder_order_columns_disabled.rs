// finder_test.rb:1115 `..._and_raise_on_missing_required_finder_order_columns_disabled`: with the deprecated switch off,
// `Edge.all.first` only warns ("Calling order dependent finder methods"). loco-orm has no such switch: an unordered
// `first` never compiles, so the warning case cannot be written. It is the same typed refusal as `test_first_without_order_columns`: `Edge` has no primary key,
// no implicit order column and no query constraints. `Edge` is not `Ordered`, so the
// unordered `first` does not compile; `first_in_order(order, db)` names the order (D220).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::f1::Edge;

async fn probe(db: &Db) {
    let _ = Edge::query().first().on(db).await;
}

fn main() {}
