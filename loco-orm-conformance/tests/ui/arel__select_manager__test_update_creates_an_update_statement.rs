// select_manager_test.rb:987 `test_update creates an update statement`: Arel
// compiles `UPDATE "users" SET "id" = 1`. A changeset has no setter for the
// primary key (D66.4), so the update does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().all_rows().change().set(User::id, Id::<User>::new(1));
}
// probe-expects: E0599
