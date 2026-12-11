// update_manager_test.rb:162 `@um.key = @table[:foo]`: Arel's UpdateManager holds a settable `key` the statement
// is keyed on. A changeset has no such attribute to assign (D66.4: no runtime setters), so naming one does not compile.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::query().all_rows().change().key(User::id);
}
// probe-expects: E0599
