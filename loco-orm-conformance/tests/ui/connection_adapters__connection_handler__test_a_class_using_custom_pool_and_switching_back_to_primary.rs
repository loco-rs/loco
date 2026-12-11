// connection_handler_test.rb:282 `test_a_class_using_custom_pool_and_switching_back_to_primary`: Rails gives a class its own pool
// at runtime (`klass2.establish_connection(config)`) and takes it away again (`klass2.remove_connection`). A model's database
// is an associated const fixed at compile time (`#[model(database = "..")]`); it cannot be assigned while the program runs.

use loco_orm::model::Model;
use loco_orm::prelude::*;

#[model(table = "entrants")]
pub struct Klass2 {
    pub id: Id<Klass2>,
}

fn main() {
    <Klass2 as Model>::DATABASE = loco_orm::Base("klass2");
}
