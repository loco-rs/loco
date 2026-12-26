// forbidden_attributes_protection_test.rb:28 `Company.new(type: "Client")` from unpermitted params: the inheritance column is set through the typed builder, never from a hash.

use loco_orm::prelude::*;
use std::collections::HashMap;

#[db_enum]
pub enum CompanyKind {
    #[stored("Client")]
    Client,
}

#[model(table_name = "companies", sti(column = kind))]
pub struct Company {
    pub id: Id<Company>,
    #[column(name = "type")]
    pub kind: Option<CompanyKind>,
}

fn params() -> HashMap<String, String> {
    HashMap::from([("type".to_owned(), "Client".to_owned())])
}

async fn f(db: &Db) {
    let _ = Company::new(params()).create().on(db).await;
}

fn main() {}
