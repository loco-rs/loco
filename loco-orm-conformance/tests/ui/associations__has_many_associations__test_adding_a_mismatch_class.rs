// has_many_associations_test.rb:1080 `first_firm.clients_of_firm << Topic.find(1)` raises `AssociationTypeMismatch`. `push` takes a `&Client`, so a record of another model does
// not type-check.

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

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

async fn add(firm: Firm, topic: Topic, db: &Db) -> Result<Client> {
    firm.assoc(Firm::clients).push(&topic).on(db).await
}

fn main() {}
