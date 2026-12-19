// The same for a `has_many`: `foreign_key` must be a column of the target.

use loco_orm::prelude::*;

#[model(table_name = "sa_firms")]
#[has_many(accounts: Account, foreign_key = inexistent_foreign_key)]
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
