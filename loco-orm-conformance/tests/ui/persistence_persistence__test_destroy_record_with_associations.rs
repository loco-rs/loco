// persistence_test.rb `client.destroy` then `client.name = ..` / `client.save`: the record is frozen and cannot be saved (`FrozenError`,
// `RecordNotSaved`). `delete` takes the record by value, so using it afterwards does not compile.

use loco_orm::prelude::*;

#[model(table_name = "clients")]
pub struct Client {
    pub id: Id<Client>,
    pub name: Option<String>,
}

async fn after(client: Client, db: &Db) -> Result<()> {
    client.destroy().on(db).await?;
    client.change().set(Client::name, Some("something else".to_owned())).update().on(db).await?;
    Ok(())
}

fn main() {}
