// validations/length_validation_test.rb:203 a bound of `length` is a whole number from 0, and `within` is a range.

use loco_orm::prelude::*;

#[model(primary_key = none)]
struct NegativeIs {
    #[validate(length(is = -6))]
    title: Option<String>,
}

#[model(primary_key = none)]
struct WithinNumber {
    #[validate(length(within = 6))]
    title: Option<String>,
}

#[model(primary_key = none)]
struct MinimumText {
    #[validate(length(minimum = "a"))]
    title: Option<String>,
}

#[model(primary_key = none)]
struct MaximumText {
    #[validate(length(maximum = "a"))]
    title: Option<String>,
}

#[model(primary_key = none)]
struct WithinText {
    #[validate(length(within = "a"))]
    title: Option<String>,
}

#[model(primary_key = none)]
struct IsText {
    #[validate(length(is = "a"))]
    title: Option<String>,
}

fn main() {}
