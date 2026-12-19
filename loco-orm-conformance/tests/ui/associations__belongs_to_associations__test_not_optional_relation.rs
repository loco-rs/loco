// belongs_to_associations_test.rb:163 `not_optional_relation`: with `optional: false` a new account
// with no company is not `valid?` (`errors.details[:company] == [{ error: :blank }]`). Here the
// required parent is the field's type, `Id<Company>` (not `Option<Id<Company>>`): an account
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
}

async fn create(db: &Db) -> Result<Account> {
    Account::create(NewAccount {}).on(db).await
}

fn main() {}
