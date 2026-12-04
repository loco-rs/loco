//! `associations/has_one_associations_test.rb`.
//!
//! `firm.create_account(..)` is the child create with the owner's key set (`SPEC` 5.2).
//! A whole `Account` record is compared through `AsRails` (its 64-character column).
use crate::common::gap;
use loco_orm_conformance::ar::assoc::{Account, AsRails, Company};
use loco_orm_conformance::prelude::*;

/// `fixtures :accounts, :companies, ... :authors, ...` (`has_one_associations_test.rb:40`).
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
    "posts",
    "comments",
];

#[tokio::test]
async fn associations__has_one_associations__test_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    // `assert_queries_match(/LIMIT/)`: the unit passes when every statement is limited.
    let (_, sql) = capture(firm.related(Company::account).first(&tx)).await;
    let unlimited = sql.statements.iter().any(|s| !s.contains("LIMIT"));
    check("L49", &unlimited.then_some(true));
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_does_not_use_order_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = capture(async {
        let firm = Company::find(1, &tx).await?;
        firm.related(Company::account).limit(1).all(&tx).await
    })
    .await;
    let no_order = sql.statements.iter().all(|s| !s.to_lowercase().contains("order by"));
    check("L57", &no_order);
}

#[tokio::test]
async fn associations__has_one_associations__test_with_select() {
    // `-> { select(:id, :firm_id) }` reads two attributes; a typed record always has them all.
    if gap("partial-select") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::new().type_("Firm").name("GlobalMegaCorp").create(&tx).await.unwrap();
    Account::new().firm_id(firm.id).credit_limit(1000).create(&tx).await.unwrap();
    let firm = Company::find(firm.id, &tx).await.unwrap();
    let found = firm.related(Company::account).first(&tx).await.unwrap();
    check("L371", &found.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association_with_bang() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::new().type_("Firm").name("GlobalMegaCorp").create(&tx).await.unwrap();
    Account::new().firm_id(firm.id).credit_limit(1000).create(&tx).await.unwrap();
    let firm = Company::find(firm.id, &tx).await.unwrap();
    let found = firm.related(Company::account).first(&tx).await.unwrap();
    check("L390", &found.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_finding_using_primary_key() {
    // Rails L74: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_update_with_foreign_and_primary_keys() {
    // Rails L81: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence() {
    // Rails L236: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_exclusive_dependence() {
    // Rails L249: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence_with_nil_associate() {
    // Rails L261: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_restrict_with_exception() {
    // Rails L267: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence_with_missing_association() {
    // Rails L494: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence_with_missing_association_and_nullify() {
    // Rails L501: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_save_still_works_after_accessing_nil_has_one() {
    // Rails L526: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_loading_for_new_record() {
    // Rails L772: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_polymorphic_has_one_with_touch_option_on_update_will_touch_record_by_fetching_from_database_if_needed() {
    // Rails L822: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_update() {
    // Rails L831: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_touch() {
    // Rails L838: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_destroy() {
    // Rails L845: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_empty_update() {
    // Rails L852: touch-relation
    if gap("touch-relation") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_double_belongs_to_destroys_both_from_either_end() {
    // Rails L859: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_association_enum_works_properly() {
    // Rails L899: relation-through
    if gap("relation-through") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_association_enum_works_properly_with_nested_join() {
    // Rails L908: nested-join
    if gap("nested-join") {
        return;
    }
}
