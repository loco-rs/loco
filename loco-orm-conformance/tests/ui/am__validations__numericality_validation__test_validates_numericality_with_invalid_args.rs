// validations/numericality_validation_test.rb:335 a bound of `numericality` is a number, and `within` is a range.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct GreaterThanOrEqualTo {
    #[validate(numericality(greater_than_or_equal_to = "foo"))]
    approved: Option<i64>,
}

#[model(primary_key = none)]
struct LessThanOrEqualTo {
    #[validate(numericality(less_than_or_equal_to = "foo"))]
    approved: Option<i64>,
}

#[model(primary_key = none)]
struct GreaterThan {
    #[validate(numericality(greater_than = "foo"))]
    approved: Option<i64>,
}

#[model(primary_key = none)]
struct LessThan {
    #[validate(numericality(less_than = "foo"))]
    approved: Option<i64>,
}

#[model(primary_key = none)]
struct EqualTo {
    #[validate(numericality(equal_to = "foo"))]
    approved: Option<i64>,
}

#[model(primary_key = none)]
struct Within {
    #[validate(numericality(within = "foo"))]
    approved: Option<i64>,
}

fn main() {}
