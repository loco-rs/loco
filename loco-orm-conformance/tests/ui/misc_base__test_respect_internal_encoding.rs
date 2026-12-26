// base_test.rb:876 `Encoding.default_internal` is respected when reading a string.
// Strings are UTF-8 `String`s; there is no process-wide default internal encoding to respect.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::default_internal_encoding();
}

fn main() {}
// probe-expects: E0599
