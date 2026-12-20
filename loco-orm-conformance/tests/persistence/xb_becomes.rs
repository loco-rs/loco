//! `persistence_test.rb` `becomes` rows over a subtype with an attribute of its own (unit XB, D2153):
//! `LargeClient` declares `attribute :extra_size` and an `after_initialize` that sets it to 50,
//! here a `#[transient]` with `initial = fifty`, which `becomes` applies to the target it builds.
#![allow(non_snake_case)]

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
    // `Company.new(name: "GrowingCompany")`: a saved row stands for the new one, which a
    // changeset cannot be turned into another model.
    let company = BecomesCompany::new()
        .set(BecomesCompany::name, "GrowingCompany")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `company.becomes(LargeClient)`: the attribute the company never had starts at 50.
    let client: BecomesLargeClient = company.becomes_as().unwrap();
    check("L545", &client.extra_size);
}
