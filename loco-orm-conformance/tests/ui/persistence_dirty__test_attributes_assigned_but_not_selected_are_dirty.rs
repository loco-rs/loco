// dirty_test.rb:821 `Person.select(:id).first.first_name = "Sean"` marks an attribute that was not
// selected as changed. A partial select is typed: it yields the selected columns only, so the
// record has no `first_name` to assign.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
}

async fn partial(db: &Db) -> Result<()> {
    let mut ids: Vec<Id<Person>> = Person::query().select(Person::id).all().on(db).await?;
    ids[0].first_name = Some("Sean".to_owned());
    Ok(())
}

fn main() {}
