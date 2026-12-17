use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;

#[model(table_name = "users")]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

// Rails `topics(nil)` raises at run time; a label is a `&str`, so `None` does not compile.
async fn probe(fixtures: &Fixtures, db: &Db) -> Result<User> {
    fixtures.get::<User, _>(None, db).await
}

fn main() {}
