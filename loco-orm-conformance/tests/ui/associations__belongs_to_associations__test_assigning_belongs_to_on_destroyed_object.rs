// belongs_to_associations_test.rb:80 `client.destroy!; client.firm = nil` raises `FrozenError`. `delete` takes the record by value, so writing to it
// afterwards does not compile.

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

async fn assign(mut client: Client, db: &Db) -> Result<()> {
    client.destroy().on(db).await?;
    client.firm_id = None;
    Ok(())
}

fn main() {}
