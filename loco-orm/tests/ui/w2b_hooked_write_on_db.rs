use loco_orm::prelude::*;

#[model(hooks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

impl Hooks for Note {}

// A hooked model writes only inside a transaction: `after_write` can fail a write whose
// statement has run, and only a transaction can take it back.
async fn case(db: &Db) {
    let _ = Note::new().title("a").create(db).await;
}

fn main() {}
