// `primary_key = col` names a target column as the reference, so the key column is that
// column's text already: `id_text` (the key's text) does not combine with it.
use loco_orm::prelude::*;

#[model(table_name = "pk_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "pk_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[polymorphic(Author, primary_key = name, id_text)]
    pub writer: Option<EssayWriter>,
}

fn main() {}
