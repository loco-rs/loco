use loco_orm::prelude::*;

#[model(table_name = "b7p_ui_authors")]
#[has_many(books: Book, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
}

#[model(table_name = "b7p_ui_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
}

async fn old_argument_order(db: &Db, author: &Author) -> Result<()> {
    // `db` first is the order before D156: it no longer compiles.
    author.assoc(Author::books).delete_all(db, Dependent::Nullify).await?;
    Ok(())
}

fn main() {}
