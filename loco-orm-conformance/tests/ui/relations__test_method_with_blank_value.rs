// relations_test.rb:2511 `Author.group([""])` (and `order`, `select`, `joins`, ..): a blank string in the list is ignored by Rails.
// Columns are typed in Loco, never strings, so a list holding a string is not a list of columns; rustc rejects it.

use loco_orm::prelude::*;

#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

fn blank() {
    let _ = Author::query().group([""]);
}

fn main() {}
