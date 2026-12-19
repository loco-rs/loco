// select_manager_test.rb:1047 `test_update copies where clauses when nesting is
// triggered`: Arel compiles `UPDATE "users" SET "id" = 1 WHERE ("users"."id") IN
// (SELECT … LIMIT 42)`. A changeset has no setter for the primary key (D66.4),
// so the update does not compile, with or without the limit.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::filter(User::id.eq(Id::<User>::new(10)))
        .limit(42)
        .change()
        .set(User::id, Id::<User>::new(1));
}
// probe-expects: E0599
