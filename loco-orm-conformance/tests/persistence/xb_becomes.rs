//! `persistence_test.rb` `becomes` rows over a subtype with an attribute of its own (unit XB, D2153):
//! `LargeClient` declares `attribute :extra_size` and an `after_initialize` that sets it to 50,
//! here a `#[transient]` with `initial = fifty`, which `becomes` applies to the target it builds.
#![allow(non_snake_case)]

use loco_orm::NewRow as _;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

#[db_enum]
pub enum WhichBecomes {
    #[stored("LargeClient")]
    LargeClient,
}

/// `Company`: `type` is NULL for a plain company.
#[model(table_name = "companies", sti(column = type_))]
pub struct BecomesCompany {
    pub id: Id<BecomesCompany>,
    #[column(name = "type")]
    pub type_: Option<WhichBecomes>,
    pub name: Option<String>,
}
loco_orm_conformance::ser_model!(BecomesCompany);

const fn fifty() -> i64 {
    50
}

/// `LargeClient < Client < Company`, with `attribute :extra_size, :integer`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichBecomes::LargeClient], within = [BecomesCompany]))]
pub struct BecomesLargeClient {
    pub id: Id<BecomesLargeClient>,
    #[column(name = "type")]
    pub type_: WhichBecomes,
    pub name: Option<String>,
    #[transient]
    #[column(initial = fifty)]
    pub extra_size: i64,
}
loco_orm_conformance::ser_model!(BecomesLargeClient);

#[tokio::test]
async fn persistence__test_becomes_initializes_missing_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `Company.new(name: "GrowingCompany")`
    let company = BecomesCompany::new()
        .set(BecomesCompany::name, "GrowingCompany")
        .new_record(&tx)
        .await
        .unwrap();
    // `company.becomes(LargeClient)`: the attribute the company never had starts at 50.
    let client = company.becomes::<BecomesLargeClient>();
    check("L545", &client.get(BecomesLargeClient::extra_size));
}

/// `Company` as `becomes` shows it to the test: `company.extra_size` reads the attribute the `LargeClient` left in it,
/// so the struct names it. It has no `initial`: a value there came from the client.
#[model(table_name = "companies")]
pub struct BecomesSizedCompany {
    pub id: Id<BecomesSizedCompany>,
    pub name: Option<String>,
    #[transient]
    pub extra_size: Option<i64>,
}

#[tokio::test]
async fn persistence__test_becomes_keeps_extra_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `LargeClient.new(name: "ShrinkingCompany")`
    let client = BecomesLargeClient::new()
        .set(BecomesLargeClient::name, "ShrinkingCompany")
        .new_record(&tx)
        .await
        .unwrap();
    let company = client.becomes::<BecomesSizedCompany>();
    check(
        "L553",
        &company.get(BecomesSizedCompany::extra_size).flatten(),
    );
    check("L554", &client.get(BecomesLargeClient::extra_size));
}
