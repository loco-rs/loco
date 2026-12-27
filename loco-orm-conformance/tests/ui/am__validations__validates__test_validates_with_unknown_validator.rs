// validations/validates_test.rb:131 `Person.validates :karma, unknown: true`.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Person {
    #[validate(unknown = true)]
    karma: Option<String>,
}

fn main() {}
