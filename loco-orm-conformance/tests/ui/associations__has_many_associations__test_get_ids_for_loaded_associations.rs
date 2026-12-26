// has_many_associations_test.rb:2147 `company.clients.reload; assert_no_queries { company.client_ids }`. The ids of a loaded collection are read from the sync accessor, present only on a row read with `.includes(Company::clients)`.

use loco_orm::prelude::*;

#[model(table_name = "companies")]
#[has_many(clients: Client)]
pub struct Company {
    pub id: Id<Company>,
}

#[model(table_name = "clients")]
#[belongs_to(company: Company)]
pub struct Client {
    pub id: Id<Client>,
    pub company_id: Id<Company>,
}

async fn probe(db: &Db) -> Result<()> {
    let co = Company::query().first().on(db).await?.unwrap();
    let _ = co.clients().iter().map(|c| c.id).collect::<Vec<_>>();
    Ok(())
}

fn main() {}

// probe-expects: E0599 (an accessor exists only on a row read with its relation: the guarantee is the missing method)
