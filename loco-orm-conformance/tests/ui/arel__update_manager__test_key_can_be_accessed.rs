// update_manager_test.rb:166 `@um.key`: reading back the key an UpdateManager was given. A changeset keeps no such
// attribute to read, so naming one does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().all_rows().change().key();
}
// probe-expects: E0599
