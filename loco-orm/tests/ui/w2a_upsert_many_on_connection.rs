use loco_orm::prelude::*;

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
}

// Many rows need a transaction; a plain `Db` is refused.
async fn go(db: &Db) -> Result<u64> {
    Book::upsert_many([Book::new().isbn("1")])
        .on_conflict(Book::isbn)
        .ignore()
        .run(db)
        .await
}

fn main() {}
