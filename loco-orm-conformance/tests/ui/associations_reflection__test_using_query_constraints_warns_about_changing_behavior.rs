// reflection_test.rb:700 `ActiveRecord::Reflection.create(:has_many, :clients, nil, { query_constraints: [:firm_id, :firm_name] }, Firm)`
// raises `ConfigurationError`: "Setting `query_constraints:` option on `Firm.has_many :clients` is not
// allowed. To get the same behavior, use the `foreign_key` option instead." A relation over several
// columns is `foreign_key = (a, b)`; `query_constraints = ..` on a relation does not compile.

use loco_orm::prelude::*;

#[model(table_name = "clients")]
pub struct Client {
    pub id: Id<Client>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
}

#[model(table_name = "firms")]
#[has_many(clients: Client, query_constraints = (firm_id, firm_name))]
pub struct Firm {
    pub id: Id<Firm>,
}

fn main() {}
