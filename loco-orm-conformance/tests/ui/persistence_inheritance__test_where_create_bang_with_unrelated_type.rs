// inheritance_test.rb:352 `Company.where(type: "Account").create!`: Rails raises `SubclassNotFound`.
// Here a kind of another model's enum (`Account`'s) is a different type, not a kind of this hierarchy (E0308),
// and a runtime string never reaches the column.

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
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<WhichCompany>,
    pub name: Option<String>,
}

async fn run(db: &Db) -> Result<Company> {
    Company::new().set(Company::type_, WhichAccount::Account).create().on(db).await
}

fn main() {}
