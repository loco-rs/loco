// postgresql/deferred_constraints_test.rb:50 `@connection.set_constraints(:invalid)` raises
// `ArgumentError`. The mode is a `ConstraintMode` (`Deferred` or `Immediate`): another value is not one.

use loco_orm::constraints::{set_constraints, ConstraintMode};
use loco_orm::prelude::*;

async fn bad(db: &Db) {
    let _ = set_constraints(db, ConstraintMode::Invalid, &[]).await;
}

fn main() {}
// probe-expects: E0599
