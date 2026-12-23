// error_test.rb:217 `error != person` is true and raises nothing. Only two errors compare: `==`
// with a value of another type does not compile.

use loco_orm::error::{ValidationError};
use loco_orm::prelude::*;

#[model(primary_key = none)]
pub struct Person {
    pub name: Option<String>,
    pub baz: Option<String>,
}

fn compare(error: &ValidationError, person: &Person) -> bool {
    error != person
}

fn main() {}
// probe-expects: E0277
