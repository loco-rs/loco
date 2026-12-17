// validations_test.rb:169 `topic.wibble.gsub!("-", "")` changes the attribute's string in place, and
// the numericality validation then reads the changed text. A record read through `&` cannot be
// mutated, and a changeset takes a value, not a place: the in-place edit does not compile.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn edit(topic: &Topic) {
    if let Some(title) = topic.title.as_mut() {
        title.retain(|c| c != '-');
    }
}

fn main() {}
