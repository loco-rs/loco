// locking_test.rb:913 `with_lock` inside `while_preventing_writes` raises `ReadOnlyError`. A
// row lock needs the primary: the locking read does not compile on a `Replica`.

use loco_orm::prelude::*;

#[model(table = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
}

async fn lock(db: &Db) -> Result<Person> {
    Person::query().for_update().find(Id::new(1), &db.replica()).await
}

fn main() {}
