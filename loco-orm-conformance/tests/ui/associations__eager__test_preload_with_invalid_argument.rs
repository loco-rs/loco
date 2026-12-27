// eager_test.rb:1537 `Author.preload(10)` raises `ArgumentError` ("Association names must be Symbol or String, got: Integer"). `includes` takes a relation, so an
// integer is not one. `Author.preload(:does_not_exists)` raises `AssociationNotFoundError`: a relation the model does not have
// is a constant that does not exist.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

async fn load(db: &Db) -> Result<Vec<Author>> {
    Author::query().includes(10).all().on(db).await
}

async fn load_unknown(db: &Db) -> Result<Vec<Author>> {
    Author::query().includes(Author::does_not_exists).all().on(db).await
}

fn main() {}
