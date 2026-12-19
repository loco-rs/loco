// select_manager_test.rb:1035 `test_update copies where clauses`: Arel compiles
// `UPDATE "users" SET "id" = 1 WHERE "users"."id" = 10`. A changeset has no
// setter for the primary key (D66.4), so the update does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::filter(User::id.eq(Id::<User>::new(10)))
        .change()
        .set(User::id, Id::<User>::new(1));
}
// probe-expects: E0599
