// belongs_to_associations_test.rb:1631. `citibank.firm_id = apple.id.to_s` writes the key as a string, and Rails' stale
// tracking casts it back to the integer before comparing. A foreign key is typed here (`Id<Company>`), so the string spelling
// is a type error at compile time and there is no stale-state comparison to make.

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::Account;

fn main() {
    let _ = Account::new().set(Account::firm_id, "5");
}
