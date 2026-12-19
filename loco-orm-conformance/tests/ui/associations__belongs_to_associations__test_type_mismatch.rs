// belongs_to_associations_test.rb:269 `Account.find(1).firm = Project.find(1)` raises `AssociationTypeMismatch`. The foreign key is an `Id<Firm>`: the id of a
// project does not type-check.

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

async fn assign(client: Client, project: Project, db: &Db) -> Result<Client> {
    client.change().set(Client::firm_id, project.id).update().on(db).await
}

fn main() {}
