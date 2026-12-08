// reflection_test.rb:700 `ActiveRecord::Reflection.create(:has_many, :clients, nil,
// { query_constraints: [..] }, Firm)` raises `ConfigurationError` ("Setting `query_constraints:`
// option on `Firm.has_many :clients` is not allowed. To get the same behavior, use the
// `foreign_key` option instead."), and so does `has_one`. The option is rejected when the
// model is declared.

use loco_orm::prelude::*;

#[model(table = "clients")]
pub struct Client {
    pub id: Id<Client>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
}

#[model(table = "firms")]
#[has_many(clients: Client, query_constraints = (firm_id, firm_name))]
pub struct Firm {
    pub id: Id<Firm>,
}

#[model(table = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
}

#[model(table = "owners")]
#[has_one(account: Account, query_constraints = (firm_id, firm_name))]
pub struct Owner {
    pub id: Id<Owner>,
}

fn main() {}
