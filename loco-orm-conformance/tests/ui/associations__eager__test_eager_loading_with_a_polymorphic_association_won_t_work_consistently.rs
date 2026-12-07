// eager_test.rb:1623 `authors(:david).essays.eager_load(:writer)` over a polymorphic association raises `EagerLoadPolymorphicError`. A `morph_to` relation has no target
// table to join, so it is not an `eager_load` relation.

use loco_orm::prelude::*;

#[model(table = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table = "essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[morph_to(Author)]
    pub writer: Writer,
}

async fn load(db: &Db) -> Result<Vec<Essay>> {
    Essay::query().eager_load(Essay::writer).all(db).await
}

fn main() {}
