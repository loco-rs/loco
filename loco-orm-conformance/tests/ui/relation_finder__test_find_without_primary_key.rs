// finder_test.rb:1935 `Matey.find(1)` raises `UnknownPrimaryKey`. A model without a key is not `Keyed`, and `find` asks for that.
use loco_orm::prelude::*;

#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub name: String,
}

async fn find(db: &Db) -> Result<Matey> {
    Matey::query().find(1).on(db).await
}

fn main() {}
