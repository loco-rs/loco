// left_outer_join_association_test.rb:81 `Author.left_outer_joins('LEFT OUTER JOIN "posts" ON ...')` raises `ArgumentError`. `left_joins` takes a relation of the model, so a SQL string
// does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

async fn load(db: &Db) -> Result<Vec<Author>> {
    Author::query().left_joins("LEFT OUTER JOIN \"posts\" ON \"posts\".\"user_id\" = \"users\".\"id\"").all().on(db).await
}

fn main() {}
