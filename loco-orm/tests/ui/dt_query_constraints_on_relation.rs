// Rails raises `ConfigurationError` for `query_constraints:` on an association: a relation over
// several columns is `foreign_key = (a, b)`.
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
