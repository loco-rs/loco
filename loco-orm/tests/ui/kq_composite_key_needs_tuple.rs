use loco_orm::prelude::*;

// `Cpk::Book.destroy([1, 2])`: ids that are not `[author_id, id]` pairs. A composite key is a
// tuple; a bare integer is not one.
#[model(table = "ui_books", key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

async fn run(db: &Db) -> Result<()> {
    Book::find_many([1, 2], db).await?;
    Ok(())
}

fn main() {}
