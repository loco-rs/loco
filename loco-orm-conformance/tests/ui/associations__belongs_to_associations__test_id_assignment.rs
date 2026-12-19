// belongs_to_associations_test.rb:307 `citibank.firm_id = apple` (a record in the key attribute) leaves the key nil. The foreign key is an `Id<Firm>`: a
// record does not type-check.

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

async fn assign(client: Client, apple: Firm, db: &Db) -> Result<Client> {
    client.change().set(Client::firm_id, apple).update().on(db).await
}

fn main() {}
