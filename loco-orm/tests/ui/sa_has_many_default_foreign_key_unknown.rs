// Without `foreign_key` the column is `<owner>_id`; a target that lacks it is the same error
// (Rails: `InvalidForeignKey`-style `UnknownAttributeError` on the first write).

use loco_orm::prelude::*;

#[model(table_name = "sa_firms")]
#[has_many(accounts: Account)]
pub struct Firm {
    pub id: Id<Firm>,
}

#[model(table_name = "sa_accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub company_id: i64,
}

fn main() {}
// probe-expects: E0599
