// validations/with_validation_test.rb:133 `validates_with ValidatorPerEachAttribute`, without `attributes:`. The
// attribute is the field the rule is on, so a validator for one attribute is not one for the model.

use loco_orm::prelude::*;

struct ValidatorPerEachAttribute;

impl<M: loco_orm::model::Model> EachValidator<M, String> for ValidatorPerEachAttribute {
    fn validate_each(&self, _: &Validator<'_, M>, _: &'static str, _: Option<&String>) {}
}

#[model(primary_key = none, validate(with = ValidatorPerEachAttribute))]
struct Topic {
    title: Option<String>,
}

fn main() {}
