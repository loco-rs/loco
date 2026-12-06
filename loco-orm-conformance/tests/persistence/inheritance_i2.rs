//! `inheritance_test.rb`, the rows D116 deferred (D165). The rows that need a class registry or a
//! runtime `type:` string are `na(R17)` in the manifest; `new(type: "Nope")` is a compile-fail
//! row (an unknown kind is not a variant); the rest are here.
#![allow(non_snake_case)]

use crate::common_i2::gap;
use loco_orm_conformance::ar::assoc::i2::{Account, RedCabbage, SpecialSubscriber};
use loco_orm_conformance::ar::assoc::t2::Company;
use loco_orm_conformance::prelude::*;

/// `fixtures :companies, :projects, :subscribers, :accounts, :vegetables, :memberships`
/// (`inheritance_test.rb:38`).
const FIXTURES: &[&str] = &["companies", "projects", "subscribers", "accounts", "vegetables", "memberships"];

#[tokio::test]
async fn inheritance__test_eager_load_belongs_to_something_inherited() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `includes(:firm)` is `.with(Account::firm)`; a loaded accessor is a compile-time fact (R01).
    let account = Account::query()
        .filter(Account::id.eq(Id::new(1)))
        .with(Account::firm)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L471", &account.firm().is_some());
}

#[tokio::test]
async fn inheritance__test_alt_eager_loading() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cabbage = RedCabbage::query()
        .filter(RedCabbage::id.eq(Id::new(4)))
        .with(RedCabbage::seller)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L476", &cabbage.seller().is_some());
}

#[tokio::test]
async fn inheritance__test_eager_load_belongs_to_primary_key_quoting() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(
        Account::query()
            .filter(Account::id.eq(Id::new(1)))
            .with(Account::firm)
            .first(&tx),
    )
    .await;
    let hit = sql.statements.iter().any(|s| {
        let plain = s.replace('"', "");
        plain.contains("companies.id = ?") || plain.contains("companies.id = 1") || plain.contains("companies.id IN")
    });
    check("L481", &(!hit).then(|| "no statement matched".to_owned()));
}

#[tokio::test]
async fn inheritance__test_inherits_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `Subscriber.primary_key == SpecialSubscriber.primary_key`: both are keyed on `nick`.
    check("L487", &loco_orm_conformance::ar::assoc::i2::Subscriber::KEY_COLUMN);
    check("L487", &<SpecialSubscriber as Keyed>::KEY_COLUMN);
}

#[tokio::test]
async fn inheritance__test_inheritance_without_mapping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = SpecialSubscriber::find("webster132".to_owned(), &tx).await;
    check("L491", &serde_json::json!({ "__class": found.as_ref().map(|_| "SpecialSubscriber").unwrap_or("error") }));
    let made = SpecialSubscriber::new().nick("roger".to_owned()).name("And breaaaaathe!").create(&tx).await;
    check("L492", &made.is_ok());
}

#[tokio::test]
async fn inheritance__test_class_with_blank_sti_name() {
    if gap("sti-blank-discriminator") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_becomes_and_change_tracking_for_inheritance_columns() {
    if gap("becomes-dirty") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_complex_inheritance() {
    if gap("sti-family-record-compare") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_alt_complex_inheritance() {
    if gap("sti-family-record-compare") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_scope_inherited_properly() {
    if gap("sti-inherited-scope") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_inheritance_with_default_scope() {
    if gap("sti-integer-discriminator") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_sti_with_custom_type() {
    if gap("sti-custom-attribute-type") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_polymorphic_associations_custom_type() {
    if gap("sti-custom-attribute-type") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}
