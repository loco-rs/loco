// inheritance_test.rb:356 `test_new_with_unrelated_namespaced_type`: Rails raises `SubclassNotFound` for `Company.new(type: "Namespaced::Company")`. The
// discriminator is a `#[db_enum]` of the hierarchy's class names, so a kind that is not a variant
// is an unresolved item and a runtime string never reaches the column.

use loco_orm::prelude::*;

#[db_enum]
pub enum WhichCompany {
    #[stored("Firm")]
    Firm,
}

#[model(table = "companies", sti(column = type_))]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<WhichCompany>,
    pub name: Option<String>,
}

async fn run(db: &Db) -> Result<Company> {
    Company::new().type_(WhichCompany::Namespaced).create(db).await
}

fn main() {}
