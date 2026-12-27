use loco_orm::prelude::*;
use loco_orm::Key;

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    pub color: Option<String>,
}

#[model(table_name = "members")]
pub struct Member {
    pub id: Id<Member>,
    pub name: String,
}

fn key_over_a_text_column() {
    // A key reads a field of a `Json<T>` document: `name` is text, not a document.
    let _ = Key::<Member, Settings, Option<String>>::new(Member::name, |s| s.color.clone());
}

fn main() {}
