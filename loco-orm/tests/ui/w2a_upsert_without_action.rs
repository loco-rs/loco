use loco_orm::prelude::*;

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
}

async fn go(db: &Db) -> Result<u64> {
    // Nothing says what a conflict does: `run` does not exist yet.
    Book::upsert(Book::new().set(Book::isbn, "1")).on_conflict(Book::isbn).run(db).await
}

fn main() {}
