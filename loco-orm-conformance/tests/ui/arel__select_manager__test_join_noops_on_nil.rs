// select_manager_test.rb:594 `manager.join(nil)` is a no-op in Arel. A join takes the relation it joins; "nothing" is not one, so
// there is no spelling to write and rustc rejects it.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().join(None);
}
