// locking_test.rb:320 `update(lock_version: nil)` writes a nil lock version (Rails raises, or
// reports "is not a number" when validated). The version is the database's to move: a changeset
// has no setter for it, so nil cannot be assigned.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
    #[lock_version]
    pub lock_version: i32,
}

async fn clear(person: Person, db: &Db) -> Result<Person> {
    person.change().set(Person::lock_version, None).update().on(db).await
}

fn main() {}
// probe-expects: E0599
