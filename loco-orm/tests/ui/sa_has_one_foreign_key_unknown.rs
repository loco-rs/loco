// has_one_associations_test.rb `test_create_with_inexistent_foreign_key_failing`: Rails raises
// `UnknownAttributeError` at the first write. The target has no such column.

use loco_orm::prelude::*;

#[model(table_name = "sa_firms")]
#[has_one(account: Account, foreign_key = inexistent_foreign_key)]
pub struct Firm {
    pub id: Id<Firm>,
}

#[model(table_name = "sa_accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Id<Firm>,
}

fn main() {}
// probe-expects: E0599
