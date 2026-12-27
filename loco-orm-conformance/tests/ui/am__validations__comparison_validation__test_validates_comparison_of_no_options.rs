// validations/comparison_validation_test.rb:307 `validates_comparison_of(:approved)`: nothing to compare with.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct Topic {
    #[validate(comparison)]
    approved: Option<i64>,
}

fn main() {}
