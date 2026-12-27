use loco_orm::prelude::*;

#[model(table_name = "ok_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
}

async fn run(db: &Db) -> Result<()> {
    let book = Book::find((1, 2)).on(db).await?;
    let _: CompositeKey<(i64, i64)> = book.key();
    let _ = Book::find_many([(1, 2), (3, 4)]).on(db).await?;
    let _ = Book::query().contains((1, 2)).on(db).await?;
    book.destroy().on(db).await?;
    Ok(())
}

fn main() {}
