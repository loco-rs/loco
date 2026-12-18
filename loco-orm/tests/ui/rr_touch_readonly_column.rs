// Rails' `touch(:born_at)` on an `attr_readonly` column raises `ActiveRecordError`: here it does not compile.
use loco_orm::prelude::*;

#[model(table_name = "rr_people")]
pub struct Person {
    pub id: Id<Person>,
    #[column(readonly)]
    pub born_at: Option<NaiveDateTime>,
    pub name: String,
}

async fn write(db: &Db, person: Person) -> Result<()> {
    person.touch_columns(Person::born_at).on(db).await?;
    Ok(())
}

fn main() {}
