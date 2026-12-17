// base_test.rb:1947 `connects_to` on a non-abstract class raises `NotImplementedError`.
// A model does not connect: `connects_to` is on the `Registry`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    Topic::connects_to();
}

fn main() {}
// probe-expects: E0599
