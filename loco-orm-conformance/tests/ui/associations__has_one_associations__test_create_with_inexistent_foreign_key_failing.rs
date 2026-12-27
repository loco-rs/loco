// has_one_associations_test.rb `test_create_with_inexistent_foreign_key_failing`: `has_one
// :account_with_inexistent_foreign_key, class_name: "Account", foreign_key: "inexistent"`; the first
// write raises `UnknownAttributeError`. The macro reads the key as `Account::inexistent`: a column the
// target lacks does not compile (D220).

use loco_orm::prelude::*;

#[model(table_name = "companies")]
#[has_one(account_with_inexistent_foreign_key: Account, foreign_key = inexistent)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: String,
}

#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    pub credit_limit: Option<i32>,
}

fn main() {}
// probe-expects: E0599
