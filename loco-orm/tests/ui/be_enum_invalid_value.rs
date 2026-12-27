//! Rails `enum_test.rb` `test_invalid_enum_update`: an unknown enum value is an error. Here the
//! value is a typed variant, so a string that is not a variant cannot be assigned.
use loco_orm::prelude::*;

#[db_enum]
pub enum Mood {
    Sad,
    Happy,
}

#[model(table_name = "moods")]
pub struct Row {
    pub id: Id<Row>,
    pub mood: Mood,
}

fn main() {
    let _ = Row::new().set(Row::mood, "unknown");
}
