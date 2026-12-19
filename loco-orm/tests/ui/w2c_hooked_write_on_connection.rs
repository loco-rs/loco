use loco_orm::prelude::*;
use loco_orm::Connection;

#[model(callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

impl Callbacks for Note {}

// The pool opens a transaction of its own for a hooked write; a `Connection` has no way
// to begin one, so it is refused (D87).
async fn case(conn: &Connection) {
    let _ = Note::new().set(Note::title, "a").create().on(conn).await;
}

fn main() {}
