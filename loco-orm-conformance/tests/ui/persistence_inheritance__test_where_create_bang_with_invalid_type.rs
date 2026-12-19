// inheritance_test.rb:348 `Company.where(type: "InvalidType").create!`: Rails raises `SubclassNotFound`.
// Here a kind that is not a variant of the hierarchy's `#[db_enum]` is an unresolved item (E0599),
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
    Company::new().set(Company::type_, WhichCompany::NoSuchKind).create().on(db).await
}

fn main() {}
