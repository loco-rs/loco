// multiple_db_test.rb:29 `test_swapping_the_connection`: Rails points `Course` at another connection at runtime
// (`Course.connection_specification_name = "ActiveRecord::Base"`) and expects it to lease the primary's connection.
// A model's database is an associated const fixed by `#[model(database = "..")]`; there is no setter to call, so
// a class cannot be re-pointed while the program runs (a different database is a different registry entry).

use loco_orm::prelude::*;
use loco_orm::model::Model;

#[model(table_name = "courses", database = "arunit2")]
pub struct Course {
    pub id: Id<Course>,
    pub name: String,
}

fn main() {
    <Course as Model>::DATABASE = loco_orm::Base("ActiveRecord::Base");
}
