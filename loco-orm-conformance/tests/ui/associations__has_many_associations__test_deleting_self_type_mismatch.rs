// has_many_associations_test.rb:1798 `david.projects.delete(Project.find(1).developers)` raises `AssociationTypeMismatch`. `delete` takes a `&Client`, so a collection does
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

async fn delete(firm: Firm, others: Vec<Client>, db: &Db) -> Result<u64> {
    firm.assoc(Firm::clients).delete(&others).on(db).await
}

fn main() {}
