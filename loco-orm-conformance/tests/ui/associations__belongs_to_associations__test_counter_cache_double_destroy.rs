// belongs_to_associations_test.rb:1001 `topic.replies.first.destroy` twice leaves the counter cache right. `delete` takes the record by value, so a second
// delete of the same record does not compile.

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

async fn twice(client: Client, db: &Db) -> Result<()> {
    client.destroy().on(db).await?;
    client.destroy().on(db).await
}

fn main() {}
