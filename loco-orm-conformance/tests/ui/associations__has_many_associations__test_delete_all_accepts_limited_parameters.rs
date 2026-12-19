// has_many_associations_test.rb:1669 `firm.dependent_clients_of_firm.delete_all(:destroy)` raises `ArgumentError` (only `:delete_all` and `:nullify`). `Dependent` has no `Destroy`
// variant, so the strategy cannot be named.

use loco_orm::prelude::*;

#[model(table_name = "firms")]
#[has_many(clients: Client)]
pub struct Firm {
    pub id: Id<Firm>,
    pub name: Option<String>,
}

#[model(table_name = "clients")]
#[belongs_to(firm: Firm)]
pub struct Client {
    pub id: Id<Client>,
    pub name: Option<String>,
    pub firm_id: Option<Id<Firm>>,
}

#[model(table_name = "projects")]
pub struct Project {
    pub id: Id<Project>,
}

async fn clear(firm: Firm, db: &Db) -> Result<u64> {
    firm.assoc(Firm::clients).delete_all(Dependent::Destroy).on(db).await
}

fn main() {}
// probe-expects: E0599
