// persistence_test.rb `Client.new(name: ..).destroy`: a new record is frozen and cannot be saved. A create shape has no `delete`: it is not a row, so there is
// nothing to delete and the call does not compile.

use loco_orm::prelude::*;

#[model(table_name = "clients")]
pub struct Client {
    pub id: Id<Client>,
    pub name: Option<String>,
}

async fn remove(db: &Db) -> Result<()> {
    Client::new().set(Client::name, Some("37signals".to_owned())).destroy(db).await
}

fn main() {}
