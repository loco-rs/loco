// base_test.rb:2009 `connected_to_many` with a model class raises.
// `Base` takes no model classes: roles are switched on the `Registry`.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn probe() {
    loco_orm::Base::connected_to_many_classes();
}

fn main() {}
// probe-expects: E0599
