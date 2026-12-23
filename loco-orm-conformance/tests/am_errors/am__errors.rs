//! `errors_test.rb`.

use loco_orm::error::ValidationErrors;
use loco_orm_conformance::prelude::*;

/// `ErrorsTest::Person`, a class without a table (PORTING.md, "ActiveModel"), with the attributes
/// the tests file errors under.
#[model(primary_key = none)]
struct Person {
    foo: Option<String>,
    baz: Option<String>,
}

#[tokio::test]
async fn am__errors__test_attribute_names_returns_the_error_attributes() {
    let _cx = Cx::active_model().await;
    let mut errors = ValidationErrors::new();
    errors.add(Person::foo, "omg");
    errors.add(Person::baz, "zomg");
    // Rails answers symbols; `Sym` is how a Rust name is compared with one.
    let names: Vec<Sym> = errors.attribute_names().into_iter().map(Sym::new).collect();
    check("L122", &names);
}
