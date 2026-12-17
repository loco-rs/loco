// has_many_associations_test.rb:1043 `Firm.new.plain_clients.create!` raises `RecordNotSaved` ("You cannot call create unless the parent is saved"). A collection writer is reached from
// a stored record with a key: a `NewFirm` builder has no `assoc`.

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

async fn create(db: &Db) -> Result<Client> {
    Firm::new().assoc(Firm::clients).create(Client::new().set(Client::name, "Whoever"), db).await
}

fn main() {}
// probe-expects: E0599
