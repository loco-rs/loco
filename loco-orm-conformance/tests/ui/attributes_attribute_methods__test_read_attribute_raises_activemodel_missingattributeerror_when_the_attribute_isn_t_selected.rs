// attribute_methods_test.rb:474 `Computer.select(:id, :extendedWarranty).first[:developer]` raises
// `MissingAttributeError`. A partial select yields the selected columns only, so the unselected
// attribute is not a field of what the query returns.

use loco_orm::prelude::*;

#[model(table_name = "computers")]
pub struct Computer {
    pub id: Id<Computer>,
    pub developer: i32,
}

async fn partial(db: &Db) -> Result<i32> {
    let ids: Vec<Id<Computer>> = Computer::query().select(Computer::id).all().on(db).await?;
    Ok(ids[0].developer)
}

fn main() {}
