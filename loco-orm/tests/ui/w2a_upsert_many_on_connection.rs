use loco_orm::prelude::*;
use loco_orm::Connection;

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
}

// Many rows need a transaction or a pool; a `Connection` is refused.
async fn go(db: &Connection) -> Result<u64> {
    Book::upsert_all([Book::new().set(Book::isbn, "1")])
        .on_conflict(Book::isbn)
        .ignore()
        .run().on(db)
        .await
}

fn main() {}
