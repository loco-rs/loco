// locking_test.rb:166 `Person.new(first_name: "anika", lock_version: nil)`. The lock version
// is an `i32` column, so a nil version is not a value the setter accepts.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
    #[lock_version]
    pub lock_version: i32,
}

async fn create(db: &Db) -> Result<Person> {
    Person::new().set(Person::first_name, "anika").set(Person::lock_version, None).create().on(db).await
}

fn main() {}
