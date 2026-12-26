// A `has_many(.., as = ..)` over a reference it cannot compare with its key: `id_text`, or a
// column of this model that the relation does not name.
use loco_orm::prelude::*;

#[model(table_name = "authors")]
#[has_many(notes: Note, as = holder)]
#[has_many(essays: Essay, as = writer)]
#[has_many(others: Essay, as = writer, primary_key = pen_name)]
#[has_many(right: Essay, as = writer, primary_key = name)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub pen_name: String,
}

#[model(table_name = "notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Author, id_text)]
    pub holder: NoteHolder,
}

#[model(table_name = "essays")]
pub struct Essay {
    pub id: Id<Essay>,
    #[polymorphic(Author, primary_key = name)]
    pub writer: Option<EssayWriter>,
}

fn main() {}
