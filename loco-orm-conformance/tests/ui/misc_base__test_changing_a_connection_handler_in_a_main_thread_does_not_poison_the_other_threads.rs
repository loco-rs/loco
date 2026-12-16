// base_test.rb:1750 changing the handler in the main thread does not change other threads'.
// There is no ambient connection handler, so there is nothing to poison.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    loco_orm::Base::set_connection_handler();
}

fn main() {}
// probe-expects: E0599
