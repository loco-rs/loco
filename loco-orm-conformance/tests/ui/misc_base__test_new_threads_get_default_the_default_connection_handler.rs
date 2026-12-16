// base_test.rb:1735 a new thread gets the default connection handler.
// There is no per-thread ambient handler: a `Db` or `Registry` is passed to each call.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    loco_orm::Base::default_connection_handler();
}

fn main() {}
// probe-expects: E0599
