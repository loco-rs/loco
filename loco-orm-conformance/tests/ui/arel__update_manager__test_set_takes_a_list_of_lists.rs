// update_manager_test.rb:93 `test_set takes a list of lists`: Arel sets
// `"id" = 1, "name" = 'hello'`. A changeset has no setter for the primary key
// (D66.4, SPEC §6.3), so changing a key does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query()
        .all_rows()
        .change()
        .set(User::id, Id::<User>::new(1))
        .set(User::name, Some("hello".to_owned()));
}
// probe-expects: E0599
