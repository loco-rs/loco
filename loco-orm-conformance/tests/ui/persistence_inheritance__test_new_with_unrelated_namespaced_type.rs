// inheritance_test.rb:356 `Namespaced::Company.new(type: "Firm")`: Rails raises `SubclassNotFound`.
// `Firm` is no kind of that family. Here the kind of another family (`WhichAccount`) is no value of the
// `type` column (E0277), and a runtime string never reaches it.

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
