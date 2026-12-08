// associations_test.rb:899 `Preloader.new(records: [book, post], associations: :author)` with `book.author` already loaded sends nothing. `Preloader::on` takes plain rows; a row that carries its author is a `book::With<..>`, a different type, so a loaded association cannot be handed to a preloader to be skipped.

use loco_orm::prelude::*;

#[model(table = "books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
}

#[model(table = "authors")]
pub struct Author {
    pub id: Id<Author>,
}

async fn probe(db: &Db) -> Result<()> {
    let book = Book::query().with(Book::author).first(db).await?.unwrap();
    let _ = Preloader::on(vec![book]).with(Book::author).run(db).await?;
    Ok(())
}

fn main() {}
