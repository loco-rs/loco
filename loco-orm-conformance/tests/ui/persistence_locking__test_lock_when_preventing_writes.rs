// locking_test.rb:876 a lock taken inside `while_preventing_writes` raises `ReadOnlyError`. A row
// lock needs the primary: `for_update` does not compile against a `Replica`.

use loco_orm::prelude::*;

#[model(table = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
}

async fn lock(db: &Db) {
    let _ = Person::query().for_update().find(Id::new(1), &db.replica()).await;
}

fn main() {}
