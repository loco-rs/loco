// base_test.rb:1346 `klass.table_name = "foo"`, then `"bar"`: the quoted name follows. A model's table is a constant of its type.
use loco_orm::Model;
use loco_orm_conformance::models::FunnyJoke;

fn main() {
    <FunnyJoke as Model>::TABLE = "bar";
}
