// attributes_test.rb:367 `attribute :no_type` takes an integer in one record and a string in the next. A field has one type; the
// setter takes that type and nothing else, so an integer written to a text field does not type-check.

use loco_orm::prelude::*;
use loco_orm_conformance::models::Topic;

fn main() {
    let _ = Topic::new().set(Topic::title, 1_i64);
}
