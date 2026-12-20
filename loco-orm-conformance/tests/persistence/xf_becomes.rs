//! `persistence_test.rb`: `becomes` of an unsaved record carries its values and its changes (D2530).

use loco_orm::NewRow;
use loco_orm_conformance::ar::assoc::t2::{Client, Company};
use loco_orm_conformance::prelude::*;

#[tokio::test]
async fn persistence__test_becomes_includes_changed_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `company = Company.new(name: "37signals"); client = company.becomes(Client)`.
    let company = Company::new()
        .set(Company::name, "37signals")
        .unsaved(&tx)
        .await
        .unwrap();
    let client = company.becomes::<Client>();
    check("L516", &client.get(Client::name));
    let changed: Vec<&str> = client
        .changed()
        .iter()
        .map(loco_orm::ColumnRef::name)
        .collect();
    check("L517", &changed);
}

/// `Company` with `validates_presence_of :name`, and its `Client`.
#[model(table_name = "companies", sti(column = type_))]
pub struct ValidatedCompany {
    pub id: Id<ValidatedCompany>,
    #[column(name = "type")]
    pub type_: Option<loco_orm_conformance::ar::assoc::t2::WhichCompany>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    #[validate(presence)]
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}

#[model(
    table_name = "companies",
    sti(column = type_, kinds = [loco_orm_conformance::ar::assoc::t2::WhichCompany::Client])
)]
pub struct ValidatedClient {
    pub id: Id<ValidatedClient>,
    #[column(name = "type")]
    pub type_: loco_orm_conformance::ar::assoc::t2::WhichCompany,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    #[validate(presence)]
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}

#[tokio::test]
async fn persistence__test_becomes_includes_errors() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `company = Company.new(name: nil)`: not valid.
    let mut company = ValidatedCompany::new().unsaved(&tx).await.unwrap();
    loco_orm_conformance::oracle::check_held("L472", &["refute_predicate"], !company.validate());
    // `client = company.becomes(Client)`: it shares the errors.
    let client = company.becomes::<ValidatedClient>();
    check(
        "L475",
        &client
            .errors()
            .attribute_names()
            .into_iter()
            .map(loco_orm_conformance::mig::Sym::new)
            .collect::<Vec<_>>(),
    );
}
