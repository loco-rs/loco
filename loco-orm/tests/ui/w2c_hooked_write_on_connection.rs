use loco_orm::prelude::*;

#[model(hooks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

impl Hooks for Note {}

// The pool opens a transaction of its own for a hooked write; a `Connection` has no way
// to begin one, so it is refused (D87).
async fn case(conn: &Connection) {
    let _ = Note::new().title("a").create(conn).await;
}

fn main() {}
