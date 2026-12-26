// insert_all_test.rb:760 `Book.insert_all! [{ unknown_attribute: "Test" }]` raises
// `UnknownAttributeError`. A row is built with one typed setter per column, so an attribute the
// model does not have is not a method.

use loco_orm::prelude::*;

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<String>,
}

async fn insert(db: &Db) -> Result<()> {
    Book::insert_all([Book::new().set(Book::unknown_attribute, "Test")]).run().on(db).await?;
    Ok(())
}

fn main() {}
// probe-expects: E0599
