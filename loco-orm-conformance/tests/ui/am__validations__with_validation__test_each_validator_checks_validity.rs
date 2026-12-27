// validations/with_validation_test.rb:127 `check_validity!` raises when the rule is declared. The constructor of
// the validator is where its options are checked: a `const` one is checked by the compiler.

use loco_orm::prelude::*;

struct ValidatorCheckValidity;

impl ValidatorCheckValidity {
    const fn new() -> Self {
        panic!("boom!")
    }
}

impl<M: loco_orm::model::Model> EachValidator<M, String> for ValidatorCheckValidity {
    fn validate_each(&self, _: &Validator<'_, M>, _: &'static str, _: Option<&String>) {}
}

const CHECKED: ValidatorCheckValidity = ValidatorCheckValidity::new();

#[model(primary_key = none)]
struct Topic {
    #[validate(with = CHECKED)]
    title: Option<String>,
}

fn main() {}
