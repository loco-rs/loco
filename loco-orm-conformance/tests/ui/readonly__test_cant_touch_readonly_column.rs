// readonly_test.rb:51 `person.touch(:born_at)` on an `attr_readonly :born_at` column raises
// `ActiveRecordError` ("born_at is marked as readonly"). `touch_columns` takes only assignable
// timestamp columns, and a `#[column(readonly)]` one is not: the call does not compile.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    #[column(readonly)]
    pub born_at: Option<NaiveDateTime>,
}

async fn touch(person: &Person, db: &Db) -> Result<Person> {
    person.touch_columns(Person::born_at).on(db).await
}

fn main() {}
// probe-expects: E0277
