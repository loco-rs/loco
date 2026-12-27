// base_test.rb:1735 a new thread gets the default connection handler, which is one for the whole process.
// loco-orm has no process-wide default: a spawned task has no scope (`Error::Scope`) until it is given a `Db` or `Registry`.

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
