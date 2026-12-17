// `primary_key = col` is given for every target or for none: the key column holds one kind
// of value.
use loco_orm::prelude::*;

#[model(table_name = "pk_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "pk_editors")]
pub struct Editor {
    pub id: Id<Editor>,
    pub name: String,
}

#[model(table_name = "pk_essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[polymorphic(Author, primary_key = name, Editor)]
    pub writer: Option<EssayWriter>,
}

fn main() {}
