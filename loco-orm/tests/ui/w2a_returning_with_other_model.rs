use loco_orm::prelude::*;
use loco_orm::expr::upper;

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub name: String,
}

#[model]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

async fn run(db: &Db) {
    let _ = Book::insert_all([Book::new().set(Book::name, "a")])
        .returning_with(upper(Shop::name)).on(db)
        .await;
}

fn main() {}
