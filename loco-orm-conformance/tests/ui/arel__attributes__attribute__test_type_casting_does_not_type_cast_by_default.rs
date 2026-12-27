// attribute_test.rb:1124 `test_does not type cast by default`: Arel takes `table["id"].eq("1")` at face value and
// writes `"foo"."id" = '1'`: a string against an integer column. A typed column accepts only its own type, so
// the comparison does not compile (D66.4, SPEC §6.2); there is nothing to cast, and nothing is left uncast.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::filter(User::id.eq("1"));
}
