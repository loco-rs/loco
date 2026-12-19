// belongs_to_associations_test.rb:95 `Client.select(:id).first.firm` raises `MissingAttributeError` (no foreign key was selected). A partial select is
// typed: it yields the selected column only, so the foreign key is not a field of the result.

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

async fn firm(db: &Db) -> Result<Option<Id<Firm>>> {
    let ids: Vec<Id<Client>> = Client::query().select(Client::id).all().on(db).await?;
    Ok(ids[0].firm_id)
}

fn main() {}
