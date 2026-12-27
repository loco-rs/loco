//! Rows of the association tests that build or create through a relation with a condition
//! (`has_many ... -> { where(name: "Microsoft") }`, `comments.where(body: ..).build`) (D123).
//!
//! `record.related(Rel)` is the relation as a query: its key condition is an equality, so
//! `Query::create` starts the new row with the owner's key as well as with the `where`
//! values. Rails' `build` returns an unsaved draft; the row is created and read as stored.

use loco_orm_conformance::ar::assoc::w1::{WAccount, WClient, WFirm};
use loco_orm_conformance::ar::assoc::{Comment, Post};
use loco_orm_conformance::fixtures::companies::FIRST_FIRM;
use loco_orm_conformance::fixtures::posts::WELCOME;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["accounts", "companies", "posts", "comments"];

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_being_set_when_initialized_from_has_many_association_with_where_clause(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::query()
        .filter(Post::id.eq(Id::new(WELCOME)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    let new_comment = welcome
        .related(Post::comments)
        .filter(Comment::body.eq("Some content"))
        .create(Comment::new())
        .on(&tx)
        .await
        .unwrap();
    check("L2576", &new_comment.body);
}

#[tokio::test]
async fn associations__has_many_associations__test_attributes_are_being_set_when_initialized_from_has_many_association_with_multiple_where_clauses(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let welcome = Post::query()
        .filter(Post::id.eq(Id::new(WELCOME)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    let new_comment = welcome
        .related(Post::comments)
        .filter(Comment::body.eq("Some content"))
        .filter(Comment::type_.eq("SpecialComment"))
        .create(Comment::new())
        .on(&tx)
        .await
        .unwrap();
    check("L2581", &new_comment.body);
    check("L2582", &new_comment.type_);
    check("L2583", &new_comment.post_id);
}

#[tokio::test]
async fn associations__has_many_associations__test_creation_respects_hash_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::query()
        .filter(WFirm::id.eq(Id::new(FIRST_FIRM)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    // `has_many :clients_like_ms_with_hash_conditions, -> { where name: "Microsoft" }`.
    let like_ms = || {
        firm.related(WFirm::clients_of_firm)
            .filter(WClient::name.eq("Microsoft"))
    };
    let ms_client = like_ms().build(WClient::new());
    let name = ms_client.get(WClient::name);
    let saved = ms_client.create().on(&tx).await;
    check("L1748", &saved.is_ok());
    // The name is there before the save and stays.
    check(
        "L1749",
        &name.filter(|n| saved.unwrap().name.as_ref() == Some(n)),
    );
    let another = like_ms().create(WClient::new()).on(&tx).await.unwrap();
    let stored = WClient::find(another.id).on(&tx).await;
    check("L1753", &stored.is_ok());
    check("L1754", &another.name);
}

#[tokio::test]
async fn associations__has_one_associations__test_build_respects_hash_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::query()
        .filter(WFirm::id.eq(Id::new(FIRST_FIRM)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    // `has_one :account_limit_500_with_hash_conditions, -> { where credit_limit: 500 }`.
    let account = firm
        .related(WFirm::account)
        .filter(WAccount::credit_limit.eq(500))
        .create(WAccount::new())
        .on(&tx)
        .await;
    check("L571", &account.is_ok());
    check("L572", &account.unwrap().credit_limit);
}

#[tokio::test]
async fn associations__has_one_associations__test_create_respects_hash_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::query()
        .filter(WFirm::id.eq(Id::new(FIRST_FIRM)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    let account = firm
        .related(WFirm::account)
        .filter(WAccount::credit_limit.eq(500))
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
    let firm = WFirm::query()
        .filter(WFirm::id.eq(Id::new(FIRST_FIRM)))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    let account = firm
        .related(WFirm::account)
        .create(WAccount::new().set(WAccount::firm_name, "Account"))
        .on(&tx)
        .await
        .unwrap();
    check("L583", &account.firm_name);
}
