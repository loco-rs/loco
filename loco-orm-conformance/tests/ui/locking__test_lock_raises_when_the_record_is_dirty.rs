// locking_test.rb:740 `person.first_name = "fooman"; person.lock!` raises RuntimeError ("Locking a record
// with unpersisted changes is not supported"): `with_lock` takes a stored record, a changeset with pending
// changes is not one, so a record cannot be locked while it holds unsaved changes.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
}

async fn f(person: Person, tx: &Transaction<'_>) {
    let dirty = person.change().set(Person::first_name, "fooman");
    let _: Result<(), Error> = tx
        .with_lock(&dirty, TxOptions::default(), async |_sp, _row| Ok(()))
        .await;
}

fn main() {}
