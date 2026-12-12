// `primary_key = col` names a target column as the reference, so the key column is that
// column's text already: `id_text` (the key's text) does not combine with it.
use loco_orm::prelude::*;

#[model(table = "pk_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "pk_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[morph_to(Author, primary_key = name, id_text)]
    pub writer: Option<EssayWriter>,
}

fn main() {}
