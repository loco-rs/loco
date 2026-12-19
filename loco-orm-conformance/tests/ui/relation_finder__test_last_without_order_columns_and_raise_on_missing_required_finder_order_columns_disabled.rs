// finder_test.rb `test_last_without_order_columns_and_raise_on_missing_required_finder_order_columns_disabled`:
// with the deprecated switch off `Edge.all.last` still raises (`IrreversibleOrderError`, "Relation has
// no order values"). There is no switch here: the unordered `last` of a model that is not `Ordered`
// does not compile (D220), and `Model::last(db)` is the same read.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::f1::Edge;

async fn probe(db: &Db) {
    let _ = Edge::last().on(db).await;
}

fn main() {}
