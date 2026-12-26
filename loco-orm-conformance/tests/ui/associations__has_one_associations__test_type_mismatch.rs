// has_one_associations_test.rb:107 `first_firm.account = Project.find(1)` raises `AssociationTypeMismatch`. `set` takes a `&Account`, so a project does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "firms")]
#[has_one(account: Account)]
pub struct Firm {
    pub id: Id<Firm>,
}

#[model(table_name = "accounts")]
#[belongs_to(firm: Firm)]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Firm>>,
}

#[model(table_name = "projects")]
pub struct Project {
    pub id: Id<Project>,
}

async fn assign(firm: Firm, project: Project, db: &Db) -> Result<Account> {
    firm.assoc(Firm::account).set(&project).on(db).await
}

fn main() {}
