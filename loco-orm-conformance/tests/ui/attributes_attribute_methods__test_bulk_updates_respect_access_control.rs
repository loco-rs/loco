// attribute_methods_test.rb:1063 a private writer is refused by `new(title: ..)` and `attributes=` (`UnknownAttributeError`).
// A draft has a setter for each column and none for any other name; an unknown column is a compile error.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    let _ = Topic::new().set(Topic::title_unknown, 1);
}

fn main() {}
// probe-expects: E0599
