// belongs_to_associations_test.rb:455/460: Rails raises `SubclassNotFound` for `client.build_firm(type: ...)`.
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
#[belongs_to(firm: Company, foreign_key = client_of)]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<WhichCompany>,
    pub client_of: Option<Id<Company>>,
    pub firm_id: Option<Id<Company>>,
    pub name: Option<String>,
}

fn run(owner: &Company) {
    let _ = owner.assoc(Company::firm).build(Company::new().set(Company::type_, WhichAccount::Account));
}

fn main() {}
