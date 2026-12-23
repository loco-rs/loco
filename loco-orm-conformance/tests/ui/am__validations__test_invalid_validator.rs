// validations_test.rb:162 `Topic.validate :i_dont_exist`: the model names a function that does not exist.

use loco_orm::prelude::*;

#[model(primary_key = none, validate = i_dont_exist)]
struct Topic {
    title: Option<String>,
}

fn main() {}
// probe-expects: E0425
