// errors_test.rb:677 `errors.merge!(errors)` changes nothing. A set cannot be read while it is
// changed, so it cannot be merged into itself.

use loco_orm::error::{ErrorKind, ValidationError, ValidationErrors};
use loco_orm::prelude::*;

#[model(primary_key = none)]
pub struct Person {
    pub name: Option<String>,
    pub baz: Option<String>,
}

fn merge(errors: &mut ValidationErrors) {
    errors.push(ValidationError::new(Person::name, ErrorKind::Invalid));
    errors.merge(&*errors);
}

fn main() {}
// probe-expects: E0502
