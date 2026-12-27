// validations/validates_test.rb:135 `Person.validates :karma, unknown: false`.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Person {
    #[validate(unknown = false)]
    karma: Option<String>,
}

fn main() {}
