use loco_orm::prelude::*;

#[model(table = "ui_books", key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
}

// A composite key is given whole, with every component: a one-tuple is not a key.
async fn run(db: &Db) -> Result<()> {
    let _ = Book::find((1,), db).await?;
    Ok(())
}

fn main() {}
