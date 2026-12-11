//! `associations/belongs_to_associations_test.rb`, the rows that were `na` (SPRINT, XD): a
//! loaded row is a snapshot (`reload_firm` is a new read), `build_*` is the shape of the new row.
use loco_orm_conformance::ar::assoc::{Account, Client, Company};
use loco_orm_conformance::ar::ds::DsClient;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "developers",
    "projects",
    "topics",
    "developers_projects",
    "computers",
    "authors",
    "author_addresses",
    "essays",
    "posts",
    "tags",
    "taggings",
    "comments",
    "sponsors",
    "members",
    "nodes",
    "cpk_books",
];

#[tokio::test]
async fn associations__belongs_to_associations__test_build_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = DsClient::find(
        Id::new(loco_orm_conformance::fixtures::companies::SECOND_CLIENT),
        &tx,
    )
    .await
    .unwrap();
    // `client.build_bob_firm`: the association's `where name: "Bob"` is the new firm's name.
    let firm = client.assoc(DsClient::bob_firm).build(Company::new());
    check("L1489", &firm.get(Company::name));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_build_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let client = Client::new()
        .type_("Client")
        .name("Client Company")
        .create(&tx)
        .await
        .unwrap();
    // `client.build_firm { |f| f.name = "Agency Company" }`: the block is the builder's call.
    let firm = client
        .assoc(Client::firm)
        .build(Company::new().name("Agency Company"));
    check("L1510", &firm.get(Company::name));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_reloading_the_belonging_object() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm_conformance::fixtures::accounts::ODEGY_ACCOUNT);
    let account = Account::query()
        .with(Account::firm)
        .filter(Account::id.eq(id))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L492", &account.firm().map(|f| f.name.clone()));
    Company::filter(Company::id.eq(account.firm().unwrap().id))
        .change()
        .name("ODEGY")
        .update_all(&tx)
        .await
        .unwrap();
    // The loaded row is a snapshot: still the old name.
    check("L494", &account.firm().map(|f| f.name.clone()));
    // `reload_firm` is one new read; `assert_no_queries { odegy_account.firm }` after it reads the
    // loaded row (no value of ours, D178).
    let (firm, sql) = capture(account.related(Account::firm).take(&tx)).await;
    check("L496", &sql.statements.len());
    check("L499", &firm.unwrap().map(|f| f.name));
}

#[tokio::test]
async fn associations__belongs_to_associations__test_resetting_the_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm_conformance::fixtures::accounts::ODEGY_ACCOUNT);
    let account = Account::query()
        .with(Account::firm)
        .filter(Account::id.eq(id))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L529", &account.firm().map(|f| f.name.clone()));
    Company::filter(Company::id.eq(account.firm().unwrap().id))
        .change()
        .name("ODEGY")
        .update_all(&tx)
        .await
        .unwrap();
    check("L531", &account.firm().map(|f| f.name.clone()));
    // `reset_firm` sends nothing and the next `firm` is one read (`assert_no_queries` has no value
    // of ours): the read after the reset is a new statement that sees the update.
    let (firm, sql) = capture(account.related(Account::firm).take(&tx)).await;
    check("L534", &sql.statements.len());
    check("L535", &firm.unwrap().map(|f| f.name));
}
