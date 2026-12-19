// join_model_test.rb:340 `authors(:david).nothings` raises `HasManyThroughAssociationNotFoundError`. A relation is an associated item of the model: one the model does not
// declare is not a name.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

async fn load(db: &Db) -> Result<Vec<Author>> {
    Author::query().includes(Author::nothings).all(db).await
}

fn main() {}
// probe-expects: E0599
