use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

// Rails `authors(:david)`: the model comes from the path, so the row's type is known without an
// annotation (`fx.get("david").on(db).await?.name` does not compile: nothing names the table).
async fn name_of(fx: &Fixtures, db: &Db) -> Result<String> {
    Ok(Author::fixture(fx, "david").on(db).await?.name)
}

fn main() {
    let _ = name_of;
}
