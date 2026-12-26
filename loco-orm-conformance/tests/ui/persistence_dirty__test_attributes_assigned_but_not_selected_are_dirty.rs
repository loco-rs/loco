// dirty_test.rb:821 `Person.select(:id).first.first_name = "Sean"` marks an attribute that was not
// selected as changed, so a save writes it. A row read with `select_partial` takes the value but
// has no changes and no save (E0599): a write names its columns itself.

use loco_orm::prelude::*;

#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: Option<String>,
}

async fn partial(db: &Db) -> Result<()> {
    let mut people = Person::query().select_partial(Person::id).all().on(db).await?;
    people[0].set(Person::first_name, "Sean".to_owned());
    people.remove(0).change().update().on(db).await?;
    Ok(())
}

fn main() {}
// probe-expects: E0599
