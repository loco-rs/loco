//! `associations/has_one_associations_test.rb`.
//!
//! `firm.create_account(..)` is the child create with the owner's key set (`SPEC` 5.2).
//! A whole `Account` record is compared through `AsRails` (its 64-character column).
use crate::common::gap;
use loco_orm_conformance::ar::assoc::{Account, AsRails, Company};
use loco_orm_conformance::ar::assoc::w1::*;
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

// ---- unit W1 (D111): the has_one writers -------------------------------------------------------
//
// `firm.account = account` is `firm.assoc(Firm::account).set(..)`/`.create(..)`; `= nil` is
// `.clear(..)`. A new record assigned to a saved owner is saved by Rails, which is `create` here.

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let apple = WFirm::new().name("Apple").create(&tx).await.unwrap();
    let citibank = WAccount::new().credit_limit(10).create(&tx).await.unwrap();
    let citibank = apple.assoc(WFirm::account).set(&tx, &citibank).await.unwrap();
    check("L116", &citibank.firm_id);
}

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment_to_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let old = firm.related(WFirm::account).first(&tx).await.unwrap().unwrap();
    firm.assoc(WFirm::account).clear(&tx).await.unwrap();
    let account = firm.related(WFirm::account).first(&tx).await.unwrap();
    check("L123", &account.as_ref().map(AsRails));
    let found = WAccount::find(old.id, &tx).await;
    check_err("L125", &found);
}

#[tokio::test]
async fn associations__has_one_associations__test_nullification_on_association_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WDependentFirm::find(6, &tx).await.unwrap();
    let old = firm.related(WDependentFirm::account).first(&tx).await.unwrap().unwrap();
    firm.assoc(WDependentFirm::account).create(&tx, WAccount::new().credit_limit(5)).await.unwrap();
    let old = WAccount::find(old.id, &tx).await.unwrap();
    check("L133", &old.firm_id);
}

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment_to_nil_after_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WDependentFirm::find(6, &tx).await.unwrap();
    let old = firm.related(WDependentFirm::account).first(&tx).await.unwrap().unwrap();
    let old_id = old.id;
    old.delete(&tx).await.unwrap();
    firm.assoc(WDependentFirm::account).clear(&tx).await.unwrap();
    let account = firm.related(WDependentFirm::account).first(&tx).await.unwrap();
    check("L212", &account.as_ref().map(AsRails));
    let found = WAccount::find(old_id, &tx).await;
    check_err("L213", &found);
}

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment_to_already_associated_record() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = WFirm::find(1, &tx).await.unwrap();
    let account = WAccount::find(1, &tx).await.unwrap();
    let current = company.related(WFirm::account).first(&tx).await.unwrap().unwrap();
    check("L229", &AsRails(&current));
    company.assoc(WFirm::account).set(&tx, &account).await.unwrap();
    let current = company.related(WFirm::account).first(&tx).await.unwrap().unwrap();
    check("L233", &AsRails(&current));
}

#[tokio::test]
async fn associations__has_one_associations__test_build() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::new().name("GlobalMegaCorp").create(&tx).await.unwrap();
    let account = firm.assoc(WFirm::account).create(&tx, WAccount::new().credit_limit(1000)).await.unwrap();
    check("L476", &AsRails(&account));
    let same = firm.related(WFirm::account).first(&tx).await.unwrap().map(|x| x.id == account.id);
    check("L477", &same.unwrap_or(false));
    let current = firm.related(WFirm::account).first(&tx).await.unwrap().unwrap();
    check("L478", &AsRails(&current));
}

#[tokio::test]
async fn associations__has_one_associations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::new().name("GlobalMegaCorp").create(&tx).await.unwrap();
    let account = firm.assoc(WFirm::account).create(&tx, WAccount::new().credit_limit(1000)).await.unwrap();
    check("L485", &AsRails(&account));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_before_save() {
    // The firm is not saved, so the account is created on its own (its key stays null).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = WAccount::new().credit_limit(1000).create(&tx).await.unwrap();
    check("L491", &AsRails(&account));
}

#[tokio::test]
async fn associations__has_one_associations__test_assignment_before_child_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let a = firm.assoc(WFirm::account).create(&tx, WAccount::new().credit_limit(1000)).await.unwrap();
    let stored = firm.related(WFirm::account).first(&tx).await.unwrap().map(|x| x.id == a.id);
    check("L519", &stored.unwrap_or(false));
    let current = firm.related(WFirm::account).first(&tx).await.unwrap().unwrap();
    check("L520", &AsRails(&current));
    check("L521", &AsRails(&a));
    let again = firm.related(WFirm::account).first(&tx).await.unwrap().unwrap();
    check("L523", &AsRails(&again));
}

#[tokio::test]
async fn associations__has_one_associations__test_reload_association_with_query_cache() {
    use loco_orm_conformance::fixtures::companies::ODEGY;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Populate the cache with a query, then with a second one (`odegy.account`).
    let odegy = Company::find(ODEGY, &cache).await.unwrap();
    let _ = odegy.related(Company::account).first(&cache).await;
    check("L447", &i64::try_from(cache.len()).unwrap_or(-1));
    // `reload_account` empties the cache and reads.
    cache.clear();
    let (_, sql) = capture(odegy.related(Company::account).first(&cache)).await;
    check("L450", &sql.statements.len());
    // The company read before the reload is gone from the cache: this is a real statement.
    let (_, sql) = capture(Company::find(ODEGY, &cache)).await;
    check("L453", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_one_associations__test_dependency_should_halt_parent_destruction() {
    use loco_orm_conformance::ar::assoc::a3::{DestroyableAuthor, UndestroyableBook};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = DestroyableAuthor::new().name("Test").create(&tx).await.unwrap();
    UndestroyableBook::new().author_id(author.id).create(&tx).await.unwrap();
    let count = async || {
        DestroyableAuthor::query().count(&tx).await.unwrap() + UndestroyableBook::query().count(&tx).await.unwrap()
    };
    let before = count().await;
    // `assert_not author.destroy`: the book's `before_destroy` halts, the author stays.
    author.delete(&tx).await.unwrap_err();
    check("L972", &(count().await - before));
}

// ---- rows W2 leaves as gaps (D122, GAPS-PP): each slug names what is missing -----------------

#[tokio::test]
async fn associations__has_one_associations__test_nullify_on_polymorphic_association() {
    if gap("polymorphic-optional-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_replacing_a_polymorphic_has_one_nullifies_the_type_column() {
    if gap("polymorphic-optional-morph") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_nullification_on_destroyed_association() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_nullification_on_cpk_association() {
    if gap("composite-key-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_for_new_record_owner_with_composite_primary_key_present() {
    if gap("composite-key-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_for_new_record_owner_with_composite_primary_key_missing() {
    if gap("composite-key-writer") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_association_change_calls_delete() {
    use loco_orm_conformance::ar::assoc::w2::{HAccount, HFirm, DESTROYED_ACCOUNT_IDS};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = HFirm::find(1, &tx).await.unwrap();
    DESTROYED_ACCOUNT_IDS.lock().unwrap().clear();
    firm.assoc(HFirm::deletable_account).create(&tx, HAccount::new().credit_limit(5)).await.unwrap();
    let ids: Vec<i64> = DESTROYED_ACCOUNT_IDS.lock().unwrap().iter().filter(|(f, _)| *f == 1).map(|(_, a)| *a).collect();
    check("L218", &ids);
}

#[tokio::test]
async fn associations__has_one_associations__test_association_change_calls_destroy() {
    use loco_orm_conformance::ar::assoc::w2::{HAccount, HFirm, DESTROYED_ACCOUNT_IDS};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = HFirm::find(1, &tx).await.unwrap();
    DESTROYED_ACCOUNT_IDS.lock().unwrap().clear();
    firm.assoc(HFirm::account).create(&tx, HAccount::new().credit_limit(5)).await.unwrap();
    let ids: Vec<i64> = DESTROYED_ACCOUNT_IDS.lock().unwrap().iter().filter(|(f, _)| *f == 1).map(|(_, a)| *a).collect();
    check("L223", &ids);
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association_with_bang_failing() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_creation_failure_replaces_existing_without_dependent_option() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_creation_failure_due_to_new_record_should_raise_error() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_replacement_failure_due_to_existing_record_should_raise_error() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_replacement_failure_due_to_new_record_should_raise_error() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_build_with_block() {
    use loco_orm_conformance::ar::assoc::w2::{Bulb, WCar};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = WCar::new().name("honda").create(&tx).await.unwrap();
    // `build` answers a create shape that cannot be read: it is stored, then read back.
    let bulb = car.assoc(WCar::bulb).build(Bulb::new().color("Red")).create(&tx).await.unwrap();
    check("L692", &bulb.color);
}

#[tokio::test]
async fn associations__has_one_associations__test_create_with_block() {
    use loco_orm_conformance::ar::assoc::w2::{Bulb, WCar};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = WCar::new().name("honda").create(&tx).await.unwrap();
    let bulb = car.assoc(WCar::bulb).create(&tx, Bulb::new().color("Red")).await.unwrap();
    check("L699", &bulb.color);
}

#[tokio::test]
async fn associations__has_one_associations__test_create_bang_with_block() {
    use loco_orm_conformance::ar::assoc::w2::{Bulb, WCar};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = WCar::new().name("honda").create(&tx).await.unwrap();
    let bulb = car.assoc(WCar::bulb).create(&tx, Bulb::new().color("Red")).await.unwrap();
    check("L706", &bulb.color);
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_transaction() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_assignment_dont_trigger_save_on_change_of_same_object() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_assignment_triggers_save_on_change_on_replacing_object() {
    if gap("association-writers-memory") {
        return;
    }
}

#[tokio::test]
async fn associations__has_one_associations__test_with_polymorphic_has_one_with_custom_columns_name() {
    if gap("polymorphic-foreign-type") {
        return;
    }
}

/// `pirate.becomes(DestructivePirate).create_dependent_ship` fails validation, and the existing
/// ship is destroyed all the same (`dependent: :destroy` runs before the failure is known).
#[tokio::test]
async fn associations__has_one_associations__test_creation_failure_replaces_existing_with_dependent_option() {
    use loco_orm_conformance::ar::assoc::t3::{DependentShip, DestructivePirate};
    let cx = Cx::new(&["pirates", "ships", "parrots"]).await;
    let tx = cx.tx().await;
    let pirate = DestructivePirate::find(Id::new(loco_orm_conformance::fixtures::pirates::BLACKBEARD), &tx)
        .await
        .unwrap();
    let original = pirate.related(DestructivePirate::dependent_ship).first(&tx).await.unwrap().unwrap();
    let created = pirate
        .assoc(DestructivePirate::dependent_ship)
        .create(&tx, DependentShip::new())
        .await;
    check("L605", &created.is_err());
    check("L606", &matches!(created, Err(loco_orm::Error::Validation(_))));
    check("L607", &DependentShip::find(original.id, &tx).await.is_err());
}
