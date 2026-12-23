// errors_test.rb:573 `errors.add(:baz, nil)` leaves `{ error: nil }` in `details`: the type is what
// the caller gave, whatever it is. An error's type is an `ErrorKind` here, so no other value and
// no "nothing" can be given.

use loco_orm::error::{ErrorKind, ValidationError, ValidationErrors};
use loco_orm::prelude::*;

#[model(primary_key = none)]
pub struct Person {
    pub name: Option<String>,
    pub baz: Option<String>,
}

fn add(errors: &mut ValidationErrors) {
    errors.push(ValidationError::new(Person::baz, None));
}

fn main() {}
// probe-expects: E0308
