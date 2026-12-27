// base_test.rb:1329 `k.inheritance_column = "my_type"`, and the name stays when the columns are read again. The column is a
// constant of the model, declared with it: it is not assigned.
use loco_orm::Model;
use loco_orm_conformance::models::FunnyJoke;

fn main() {
    <FunnyJoke as Model>::INHERITANCE_COLUMN = "my_type";
}
