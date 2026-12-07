// eager_test.rb:1537 `Author.preload(10)` raises `ArgumentError` ("Association names must be Symbol or String, got: Integer"). `with` takes a relation, so an
// integer is not one.

use loco_orm::prelude::*;

#[model(table = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

async fn load(db: &Db) -> Result<Vec<Author>> {
    Author::query().with(10).all(db).await
}

fn main() {}
