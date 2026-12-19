// join_model_test.rb:344 `authors(:david).nothings` raises `HasManyThroughAssociationNotFoundError` with "Did you mean?". The relation is an associated item, so rustc itself names
// the misspelled relation and suggests the declared one.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(nothing_here: Thing)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub author_id: Option<Id<Author>>,
}

async fn load(db: &Db) -> Result<Vec<Author>> {
    Author::query().includes(Author::nothing_hear).all(db).await
}

fn main() {}
// probe-expects: E0599
