//! Rows of the association tests that build or create through a relation with a condition
//! (`has_many ... -> { where(name: "Microsoft") }`, `comments.where(body: ..).build`) (D123).
//!
//! `record.related(Rel)` is the relation as a query: its key condition is an equality, so
//! `Query::build` starts the new record with the owner's key as well as with the `where`
//! values. The two declared relations with a condition are on `ScopedFirm`.

use loco_orm_conformance::ar::assoc::w1::{WAccount, WClient, WFirm};
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::fixtures::companies::FIRST_FIRM;
use loco_orm_conformance::fixtures::posts::WELCOME;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["accounts", "companies", "posts", "comments"];

/// `Firm` with `has_many :clients_like_ms_with_hash_conditions, -> { where name: "Microsoft" }` and
/// `has_one :account_limit_500_with_hash_conditions, -> { where credit_limit: 500 }`.
#[model(table_name = "companies")]
#[has_many(clients_like_ms_with_hash_conditions: WClient, foreign_key = client_of, scope = |q| q.filter(WClient::name.eq("Microsoft")))]
#[has_one(account_limit_500_with_hash_conditions: WAccount, foreign_key = firm_id, scope = |q| q.filter(WAccount::credit_limit.eq(500)))]
pub struct ScopedFirm {
    pub id: Id<ScopedFirm>,
    pub name: Option<String>,
}

/// `companies(:first_firm)`.
async fn first_firm(tx: &Transaction<'_>) -> ScopedFirm {
    ScopedFirm::find(Id::new(FIRST_FIRM)).on(tx).await.unwrap()
}

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_being_set_when_initialized_from_has_many_association_with_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(Id::new(WELCOME)).on(&tx).await.unwrap();
    let new_comment = welcome
        .related(Post::comments)
        .filter(Comment::body.eq("Some content"))
        .build(Comment::new());
    check("L2576", &new_comment.get(Comment::body));
}

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_being_set_when_initialized_from_has_many_association_with_multiple_where_clauses(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::find(Id::new(WELCOME)).on(&tx).await.unwrap();
    let new_comment = welcome
        .related(Post::comments)
        .filter(Comment::body.eq("Some content"))
        .filter(Comment::type_.eq("SpecialComment"))
        .build(Comment::new());
    check("L2581", &new_comment.get(Comment::body));
    check("L2582", &new_comment.get(Comment::type_));
    check("L2583", &new_comment.get(Comment::post_id));
}

#[tokio::test]
async fn associations__has_many_associations__test_creation_respects_hash_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let like_ms = firm.assoc(ScopedFirm::clients_like_ms_with_hash_conditions);
    let ms_client = like_ms.build(WClient::new());
    let saved = ms_client.create().on(&tx).await;
    check("L1748", &saved.is_ok());
    check("L1749", &saved.unwrap().name);
    let another = like_ms.create(WClient::new()).on(&tx).await.unwrap();
    let stored = WClient::find(another.id).on(&tx).await;
    check("L1753", &stored.is_ok());
    check("L1754", &another.name);
}

#[tokio::test]
async fn associations__has_one_associations__test_build_respects_hash_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let account = firm
        .assoc(ScopedFirm::account_limit_500_with_hash_conditions)
        .build(WAccount::new())
        .create()
        .on(&tx)
        .await;
    check("L571", &account.is_ok());
    check("L572", &account.unwrap().credit_limit);
}

#[tokio::test]
async fn associations__has_one_associations__test_create_respects_hash_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let account = firm
        .assoc(ScopedFirm::account_limit_500_with_hash_conditions)
        .create(WAccount::new())
        .on(&tx)
        .await;
    check("L577", &account.is_ok());
    check("L578", &account.unwrap().credit_limit);
}

#[tokio::test]
async fn associations__has_one_associations__test_attributes_are_being_set_when_initialized_from_has_one_association_with_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(Id::new(FIRST_FIRM)).on(&tx).await.unwrap();
    let account = firm
        .assoc(WFirm::account)
        .build(WAccount::new().set(WAccount::firm_name, "Account"));
    check("L583", &account.get(WAccount::firm_name));
}
