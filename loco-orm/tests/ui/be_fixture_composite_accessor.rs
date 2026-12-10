use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;

#[model(table = "orders", key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

// `get` finds the row by one `Id`; a composite-key model has none, so it does not compile
// (Rails reads the composite key from the row; use a query on both columns).
async fn probe(fixtures: &Fixtures, db: &Db) -> Result<Order> {
    fixtures.get::<Order, _>("first", db).await
}

fn main() {}
