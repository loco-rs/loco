// belongs_to_associations_test.rb:180 `required_belongs_to_config`: with `belongs_to_required_by_default` a new account
// with no company is not `valid?` (`errors.details[:company] == [{ error: :blank }]`). Here the
// config is the type of the field too, not a global default: a model that sets its other columns but
// leaves `company_id` out does not compile. The required parent is the field's type, `Id<Company>` (not `Option<Id<Company>>`): an account
// created without its `company_id` does not compile.

use loco_orm::prelude::*;

#[model(table_name = "companies")]
pub struct Company {
    pub id: Id<Company>,
}

#[model(table_name = "accounts")]
#[belongs_to(company: Company)]
pub struct Account {
    pub id: Id<Account>,
    pub company_id: Id<Company>,
    pub name: Option<String>,
}

async fn create(db: &Db) -> Result<Account> {
    Account::create(NewAccount { name: Some("Temp".into()) }).on(db).await
}

fn main() {}
