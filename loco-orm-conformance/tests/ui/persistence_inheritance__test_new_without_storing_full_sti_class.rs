// inheritance_test.rb:370 `Company.new(type: "SpecialCo")` with `store_full_sti_class` off is a
// `Company::SpecialCo`: the string is resolved to a class in the namespace. The kind is a variant of
// the hierarchy's `#[db_enum]`; a string is not one.

use loco_orm::prelude::*;

#[db_enum]
pub enum WhichCompany {
    #[stored("SpecialCo")]
    SpecialCo,
}

#[model(table_name = "companies", sti(column = type_))]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub type_: Option<WhichCompany>,
    pub name: Option<String>,
}

fn main() {
    let _ = Company::new().set(Company::type_, "SpecialCo");
}
