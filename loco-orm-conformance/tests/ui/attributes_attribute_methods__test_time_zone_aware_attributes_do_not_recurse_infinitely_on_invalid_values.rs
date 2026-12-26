// attribute_methods_test.rb:960 `record = model.new(bonus_time: [])`, then an integer: what is no time is kept as given.
// A time column holds a time: an array or an integer cannot be assigned to it.

use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub bonus_time: Option<Time>,
}

fn probe() {
    let _ = Topic::new().set(Topic::bonus_time, Vec::<i64>::new());
    let _ = Topic::new().set(Topic::bonus_time, 1_798_019_348_i64);
}

fn main() {}
