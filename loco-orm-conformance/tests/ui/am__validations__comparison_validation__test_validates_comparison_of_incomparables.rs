// validations/comparison_validation_test.rb:291 `validates_comparison_of :approved, less_than: "cat"`: an integer does not compare with a text.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(comparison(less_than = "cat"))]
    approved: Option<i64>,
}

fn main() {}
