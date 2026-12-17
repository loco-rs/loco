// base_test.rb:1719 `ActiveRecord::Base.connection_handler = ..` replaces the process's handler.
// There is no ambient connection handler to replace: a `Db` or `Registry` is passed to each call.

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
