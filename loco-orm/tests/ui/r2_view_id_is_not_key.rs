// A view never assumes `id` is its key: without `#[primary_key]` it is not `Keyed`, so
// `find` does not exist; with `#[primary_key]` it is keyed but still read-only, so a
// record has no `delete`.
use loco_orm::prelude::*;

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: String,
}

#[model(view, table_name = "ebooks")]
pub struct EbookRow {
    pub id: Id<Book>,
    pub name: String,
}

#[model(view, table_name = "ebooks")]
pub struct Ebook {
    #[primary_key]
    pub id: Id<Book>,
    pub name: String,
}

async fn read(db: &Db) -> Result<()> {
    let _ = EbookRow::find(Id::new(2), db).await?;
    let ebook = Ebook::find(Id::new(2)).on(db).await?;
    ebook.destroy().on(db).await?;
    Ok(())
}

fn main() {
    let _ = read;
}
