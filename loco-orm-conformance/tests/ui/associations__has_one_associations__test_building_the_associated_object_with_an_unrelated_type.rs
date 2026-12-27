// has_one_associations_test.rb:344/349: Rails raises `SubclassNotFound` for `firm.build_account(type: ...)`.
// Here a kind of another model's enum (`Account`'s) is a different type, not a kind of this hierarchy (E0308), and a runtime string never reaches the column.

use loco_orm::prelude::*;

#[db_enum]
pub enum WhichCompany {
    #[stored("Firm")]
    Firm,
}

#[db_enum]
pub enum WhichAccount {
    #[stored("Account")]
    Account,
}

#[model(table_name = "companies", sti(column = type_))]
#[has_one(account: Company, foreign_key = firm_id)]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<WhichCompany>,
    pub client_of: Option<Id<Company>>,
    pub firm_id: Option<Id<Company>>,
    pub name: Option<String>,
}

fn run(owner: &Company) {
    let _ = owner.assoc(Company::account).build(Company::new().set(Company::type_, WhichAccount::Account));
}

fn main() {}
