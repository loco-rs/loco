use loco_orm::prelude::*;

#[model(table_name = "ui_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
}

// Each component has its field's type.
async fn run(db: &Db) -> Result<()> {
    let _ = Book::find((1, "two")).on(db).await?;
    Ok(())
}

fn main() {}
