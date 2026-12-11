// base_test.rb:1365 `k.reset_sequence_name` on a subclass of an abstract class.
// A model is a struct: there are no abstract classes, and a key sequence is reset with `Db::reset_key_sequence`.

use loco_orm::prelude::*;

#[model(table = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::reset_sequence_name();
}

fn main() {}
// probe-expects: E0599
