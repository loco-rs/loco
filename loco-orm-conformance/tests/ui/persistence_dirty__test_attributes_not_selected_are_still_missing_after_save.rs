// dirty_test.rb:832 `Person.select(:id).first.first_name` raises `MissingAttributeError`. A partial
// select is typed: it yields the selected columns only, so the unselected attribute is not a
// field of what the query returns.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
}

async fn partial(db: &Db) -> Result<Option<String>> {
    let ids: Vec<Id<Person>> = Person::query().select(Person::id).all().on(db).await?;
    Ok(ids[0].first_name.clone())
}

fn main() {}
