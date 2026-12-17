// to_sql_test.rb:390 `Assignment.new(UnqualifiedColumn.new(id), UnqualifiedColumn.new(id))` is `"id" = "id"`. A changeset has no setter for the primary key, so the assignment does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().change().set(User::id, Id::<User>::new(1));
}
// probe-expects: E0599
