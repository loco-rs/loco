// base_test.rb:1329 `k = Class.new(Joke); k.inheritance_column = "my_type"; k.reset_column_information`: the
// column set at run time must survive. A model's inheritance column is declared with the model, not set on
// the type at run time, so there is no setter to call.

use loco_orm_conformance::models::Topic;

fn main() {
    Topic::set_inheritance_column("my_type");
}
// probe-expects: E0599
