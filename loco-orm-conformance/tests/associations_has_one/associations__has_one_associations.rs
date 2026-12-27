//! `associations/has_one_associations_test.rb`.
//!
//! `firm.create_account(..)` is the child create with the owner's key set (`SPEC` 5.2).
//! A whole `Account` record is compared through `AsRails` (its 64-character column).
use loco_orm::Graph;
use loco_orm_conformance::ar::assoc::e3::{
    self, EAccount, EClub, EExclusiveFirm, EFirm, EMembership, ERestrictedFirm, PkFirm,
};
use loco_orm_conformance::ar::assoc::w1::*;
use loco_orm_conformance::ar::assoc::{Account, AsRails, Company};
use loco_orm_conformance::oracle::{
    check_held, check_sequence_ids, known_gap, unchecked, Dialect as OracleDialect,
};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::sql::capture_counted;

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

/// The `SAVEPOINT` and `RELEASE` Rails puts around a write.
const WRAP: usize = 2;

/// `firm = Firm.create(name: "GlobalMegaCorp")`, `firm.create_account(credit_limit: 1000)` and `firm.reload.account`.
async fn create_account(tx: &Transaction<'_>) -> (EAccount, Option<EAccount>) {
    let firm = EFirm::new()
        .set(EFirm::type_, "Firm")
        .set(EFirm::name, "GlobalMegaCorp")
        .create()
        .on(tx)
        .await
        .unwrap();
    let account = firm
        .assoc(EFirm::account)
        .create(EAccount::new().set(EAccount::credit_limit, 1000))
        .on(tx)
        .await
        .unwrap();
    let firm = firm.reload().on(tx).await.unwrap();
    let read = firm.related(EFirm::account).first().on(tx).await.unwrap();
    (account, read)
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1).on(&tx).await.unwrap();
    // `assert_queries_match(/LIMIT/)`: the unit passes when every statement is limited.
    let (account, sql) = capture(firm.related(Company::account).first().on(&tx)).await;
    let account = account.unwrap().unwrap();
    check("L49/0:assert_equal", &AsRails(&account));
    check("L49/2:assert_equal", &account.credit_limit);
    let unlimited = sql.statements.iter().any(|s| !s.contains("LIMIT"));
    check("L49", &unlimited.then_some(true));
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_does_not_use_order_by() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (_, sql) = Box::pin(capture(async {
        let firm = Company::find(1).on(&tx).await?;
        firm.related(Company::account).take().on(&tx).await
    }))
    .await;
    let no_order = sql
        .statements
        .iter()
        .all(|s| !s.to_lowercase().contains("order by"));
    check("L57", &no_order);
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (account, read) = create_account(&tx).await;
    check("L371#0", &AsRails(&account));
    check("L371#0", &read.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_association_with_bang() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (account, read) = create_account(&tx).await;
    check("L390#0", &AsRails(&account));
    check("L390#0", &read.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_finding_using_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut firm = PkFirm::find(Id::new(1)).on(&tx).await.unwrap();
    let found = Account::query().find_by(Account::firm_id.eq(Id::new(*firm.id.get())));
    let found = found.on(&tx).await.unwrap();
    check("L76#0", &found.as_ref().map(AsRails));
    let account = firm.related(PkFirm::account).first().on(&tx).await.unwrap();
    check("L76#0", &account.as_ref().map(AsRails));
    // `firm.firm_id = companies(:rails_core).id`: nothing is saved, the link reads the record in hand.
    firm.firm_id = Some(6);
    let account = firm.related(PkFirm::account_using_primary_key).first();
    let account = account.on(&tx).await.unwrap();
    check("L78", &account.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_update_with_foreign_and_primary_keys() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = PkFirm::find(Id::new(1)).on(&tx).await.unwrap();
    let found = Account::query().find_by(Account::firm_name.eq(firm.name.clone().unwrap()));
    let found = found.on(&tx).await.unwrap();
    check("L84#0", &found.as_ref().map(AsRails));
    let account = firm
        .related(PkFirm::account_using_foreign_and_primary_keys)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L84#0", &account.as_ref().map(AsRails));
    let firm = firm.change().update().on(&tx).await.unwrap();
    let firm = firm.reload().on(&tx).await.unwrap();
    let again = firm
        .related(PkFirm::account_using_foreign_and_primary_keys)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L87", &again.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let num_accounts = EAccount::query().count().on(&tx).await.unwrap();
    let firm = EFirm::find(Id::new(1)).on(&tx).await.unwrap();
    let account = firm.related(EFirm::account).first().on(&tx).await.unwrap();
    check("L240", &account.as_ref().map(AsRails));
    check("L242", &e3::destroyed_account_ids(1));
    firm.destroy().on(&tx).await.unwrap();
    check("L245#0", &(num_accounts - 1));
    check(
        "L245#0",
        &(EAccount::query().count().on(&tx).await.unwrap()),
    );
    check("L246", &e3::destroyed_account_ids(1));
}

#[tokio::test]
async fn associations__has_one_associations__test_exclusive_dependence() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let num_accounts = EAccount::query().count().on(&tx).await.unwrap();
    let firm = EExclusiveFirm::find(Id::new(9)).on(&tx).await.unwrap();
    let account = firm
        .related(EExclusiveFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L253", &account.as_ref().map(AsRails));
    check("L254", &e3::destroyed_account_ids(9));
    firm.destroy().on(&tx).await.unwrap();
    check("L257#0", &(num_accounts - 1));
    check(
        "L257#0",
        &(EAccount::query().count().on(&tx).await.unwrap()),
    );
    check("L258", &e3::destroyed_account_ids(9));
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence_with_nil_associate() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WDependentFirm::new()
        .set(WDependentFirm::type_, "DependentFirm")
        .set(WDependentFirm::name, "nullify")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let whole = Company::find(*firm.id.get()).on(&tx).await;
    firm.clone().destroy().on(&tx).await.unwrap();
    check("L264", &whole.as_ref().ok().map(e3::AsClass));
}

#[tokio::test]
async fn associations__has_one_associations__test_restrict_with_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = ERestrictedFirm::new()
        .set(ERestrictedFirm::name, "restrict")
        .create()
        .on(&tx)
        .await
        .unwrap();
    firm.assoc(ERestrictedFirm::account)
        .create(EAccount::new().set(EAccount::credit_limit, 10))
        .on(&tx)
        .await
        .unwrap();
    let account = || firm.related(ERestrictedFirm::account).first().on(&tx);
    check("L271", &account().await.unwrap().as_ref().map(AsRails));
    check_err("L273", &firm.clone().destroy().on(&tx).await);
    check(
        "L274",
        &ERestrictedFirm::query()
            .filter(ERestrictedFirm::name.eq("restrict"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check("L275", &account().await.unwrap().is_some());
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence_with_missing_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    EAccount::query()
        .all_rows()
        .destroy_all()
        .on(&tx)
        .await
        .unwrap();
    let firm = EFirm::find(Id::new(1)).on(&tx).await.unwrap();
    let account = firm.related(EFirm::account).first().on(&tx).await.unwrap();
    check("L497", &account.as_ref().map(AsRails));
    firm.destroy().on(&tx).await.unwrap();
}

#[tokio::test]
async fn associations__has_one_associations__test_dependence_with_missing_association_and_nullify()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    EAccount::query()
        .all_rows()
        .destroy_all()
        .on(&tx)
        .await
        .unwrap();
    // `DependentFirm.first`
    let firm = WDependentFirm::query()
        .filter(WDependentFirm::type_.eq("DependentFirm"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let account = firm.related(WDependentFirm::account).first();
    let account = account.on(&tx).await.unwrap();
    check("L504", &account.as_ref().map(AsRails));
    firm.destroy().on(&tx).await.unwrap();
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_update() {
    // On a pool: the write opens its own transaction, which Rails counts.
    let cx = Cx::isolated(FIXTURES).await;
    let club = club_with_membership(cx.db()).await;
    let update = club.change().set(EClub::name, "Effingut").update();
    let (updated, sql, control) = capture_counted(update.on(cx.db())).await;
    updated.unwrap();
    check("L835", &(sql.statements.len() + control));
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_touch() {
    let cx = Cx::isolated(FIXTURES).await;
    let club = club_with_membership(cx.db()).await;
    let (touched, sql, control) = capture_counted(club.touch().on(cx.db())).await;
    touched.unwrap();
    // One `UPDATE`, of the membership; no transaction is opened around it (D75), which Rails counts (`WRAP`, D170).
    check("L842", &(sql.statements.len() + control + WRAP));
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_destroy() {
    let cx = Cx::isolated(FIXTURES).await;
    let club = club_with_membership(cx.db()).await;
    let (destroyed, sql, control) = capture_counted(club.destroy().on(cx.db())).await;
    destroyed.unwrap();
    check("L849", &(sql.statements.len() + control));
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_empty_update() {
    let cx = Cx::isolated(FIXTURES).await;
    let club = club_with_membership(cx.db()).await;
    let (saved, sql, control) = capture_counted(club.change().update().on(cx.db())).await;
    saved.unwrap();
    check("L856", &(sql.statements.len() + control));
}

// ---- unit W1 (D111): the has_one writers -------------------------------------------------------
//
// `firm.account = account` is `firm.assoc(Firm::account).set(..)`, of a new record `.set_new(..)`;
// `= nil` is `.clear()`.

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let apple = WFirm::new()
        .set(WFirm::name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = WAccount::new()
        .set(WAccount::credit_limit, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let citibank = apple
        .assoc(WFirm::account)
        .set(&citibank)
        .on(&tx)
        .await
        .unwrap();
    check("L116", &citibank.firm_id);
}

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment_to_nil() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1).on(&tx).await.unwrap();
    let old = firm
        .related(WFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(WFirm::account).clear().on(&tx).await.unwrap();
    let account = firm.related(WFirm::account).first().on(&tx).await.unwrap();
    check("L123", &account.as_ref().map(AsRails));
    let found = WAccount::find(old.id).on(&tx).await;
    check_err("L125", &found);
}

#[tokio::test]
async fn associations__has_one_associations__test_nullification_on_association_change() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WDependentFirm::find(6).on(&tx).await.unwrap();
    let old = firm
        .related(WDependentFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(WDependentFirm::account)
        .set_new(WAccount::new().set(WAccount::credit_limit, 5))
        .on(&tx)
        .await
        .unwrap();
    let old = WAccount::find(old.id).on(&tx).await.unwrap();
    check("L133", &old.firm_id);
}

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment_to_nil_after_destroy() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WDependentFirm::find(6).on(&tx).await.unwrap();
    let old = firm
        .related(WDependentFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let old_id = old.id;
    old.destroy().on(&tx).await.unwrap();
    firm.assoc(WDependentFirm::account)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    let account = firm
        .related(WDependentFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L212", &account.as_ref().map(AsRails));
    let found = WAccount::find(old_id).on(&tx).await;
    check_err("L213", &found);
}

#[tokio::test]
async fn associations__has_one_associations__test_natural_assignment_to_already_associated_record()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = WFirm::find(1).on(&tx).await.unwrap();
    let account = WAccount::find(1).on(&tx).await.unwrap();
    let current = company
        .related(WFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L229", &AsRails(&current));
    company
        .assoc(WFirm::account)
        .set(&account)
        .on(&tx)
        .await
        .unwrap();
    let current = company
        .related(WFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L233", &AsRails(&current));
}

#[tokio::test]
async fn associations__has_one_associations__test_build() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::new()
        .set(WFirm::name, "GlobalMegaCorp")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `firm.account = account = Account.new("credit_limit" => 1000)`
    let account = firm
        .assoc(WFirm::account)
        .set_new(WAccount::new().set(WAccount::credit_limit, 1000))
        .on(&tx)
        .await
        .unwrap();
    let held = firm.related(WFirm::account).first().on(&tx).await.unwrap();
    check("L476", &held.as_ref().map(AsRails));
    check("L477", &account.change().update().on(&tx).await.is_ok());
    let held = firm.related(WFirm::account).first().on(&tx).await.unwrap();
    check("L478", &held.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::new()
        .set(WFirm::name, "GlobalMegaCorp")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // The account is stored on its own first, then given to the firm.
    let account = WAccount::new()
        .set(WAccount::credit_limit, 1000)
        .create()
        .on(&tx)
        .await
        .unwrap();
    firm.assoc(WFirm::account)
        .set(&account)
        .on(&tx)
        .await
        .unwrap();
    let read = firm.related(WFirm::account).first().on(&tx).await.unwrap();
    check("L485", &read.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_before_save() {
    // The firm is not saved: it holds the account, whose key stays null.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let account = WAccount::new()
        .set(WAccount::credit_limit, 1000)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let firm = Graph::create(WFirm::new().set(WFirm::name, "GlobalMegaCorp"))
        .has_one(WFirm::account, Graph::of(&account));
    let held = firm.includes(WFirm::account, &account);
    check("L491", &held.then_some(AsRails(&account)));
}

#[tokio::test]
async fn associations__has_one_associations__test_assignment_before_child_saved() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1).on(&tx).await.unwrap();
    // `firm.account = a = Account.new("credit_limit" => 1000)` saves `a`.
    let a = firm
        .assoc(WFirm::account)
        .set_new(WAccount::new().set(WAccount::credit_limit, 1000))
        .on(&tx)
        .await
        .unwrap();
    let persisted = WAccount::filter(WAccount::id.eq(a.id)).exists();
    check("L519", &persisted.on(&tx).await.unwrap());
    let account = async || firm.related(WFirm::account).first().on(&tx).await.unwrap();
    check("L520", &account().await.as_ref().map(AsRails));
    check("L521", &account().await.as_ref().map(AsRails));
    let again = firm.assoc(WFirm::account).reload().on(&tx).await.unwrap();
    check("L523", &again.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_one_associations__test_reload_association_with_query_cache() {
    use loco_orm_conformance::fixtures::companies::ODEGY;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Populate the cache with a query, then with a second one (`odegy.account`).
    let odegy = Company::find(ODEGY).on(&cache).await.unwrap();
    let _ = odegy.related(Company::account).first().on(&cache).await;
    check("L447", &i64::try_from(cache.len()).unwrap_or(-1));
    // `reload_account` empties the cache and reads.
    let (_, sql) = capture(odegy.assoc(Company::account).reload().on(&cache)).await;
    check("L450", &sql.statements.len());
    // The company read before the reload is gone from the cache: this is a real statement.
    let (_, sql) = capture(Company::find(ODEGY).on(&cache)).await;
    check("L453", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_one_associations__test_dependency_should_halt_parent_destruction() {
    use loco_orm_conformance::ar::assoc::a3::{DestroyableAuthor, UndestroyableBook};
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = DestroyableAuthor::new()
        .set(DestroyableAuthor::name, "Test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    UndestroyableBook::new()
        .set(UndestroyableBook::author_id, author.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let count = async || {
        DestroyableAuthor::query().count().on(&tx).await.unwrap()
            + UndestroyableBook::query().count().on(&tx).await.unwrap()
    };
    let before = count().await;
    // `assert_not author.destroy`: the book's `before_destroy` halts, the author stays.
    author.destroy().on(&tx).await.unwrap_err();
    check("L972", &(count().await - before));
}

// ---- rows W2 leaves as gaps (D122, GAPS-PP): each slug names what is missing -----------------

#[tokio::test]
async fn associations__has_one_associations__test_association_change_calls_delete() {
    use loco_orm_conformance::ar::assoc::w2::{HAccount, HFirm, DESTROYED_ACCOUNT_IDS};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = HFirm::find(1).on(&tx).await.unwrap();
    DESTROYED_ACCOUNT_IDS.lock().unwrap().clear();
    firm.assoc(HFirm::deletable_account)
        .set_new(HAccount::new().set(HAccount::credit_limit, 5))
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<i64> = DESTROYED_ACCOUNT_IDS
        .lock()
        .unwrap()
        .iter()
        .filter(|(f, _)| *f == 1)
        .map(|(_, a)| *a)
        .collect();
    check("L218", &ids);
}

#[tokio::test]
async fn associations__has_one_associations__test_association_change_calls_destroy() {
    use loco_orm_conformance::ar::assoc::w2::{HAccount, HFirm, DESTROYED_ACCOUNT_IDS};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = HFirm::find(1).on(&tx).await.unwrap();
    DESTROYED_ACCOUNT_IDS.lock().unwrap().clear();
    firm.assoc(HFirm::account)
        .set_new(HAccount::new().set(HAccount::credit_limit, 5))
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<i64> = DESTROYED_ACCOUNT_IDS
        .lock()
        .unwrap()
        .iter()
        .filter(|(f, _)| *f == 1)
        .map(|(_, a)| *a)
        .collect();
    check("L223", &ids);
}

#[tokio::test]
async fn associations__has_one_associations__test_build_with_block() {
    use loco_orm_conformance::ar::assoc::w2::{Bulb, WCar};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = WCar::new()
        .set(WCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bulb = car
        .assoc(WCar::bulb)
        .build(Bulb::new().set(Bulb::color, "Red"));
    check("L692", &bulb.get(Bulb::color));
}

#[tokio::test]
async fn associations__has_one_associations__test_create_with_block() {
    use loco_orm_conformance::ar::assoc::w2::{Bulb, WCar};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = WCar::new()
        .set(WCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bulb = car
        .assoc(WCar::bulb)
        .create(Bulb::new().set(Bulb::color, "Red"))
        .on(&tx)
        .await
        .unwrap();
    check("L699", &bulb.color);
}

#[tokio::test]
async fn associations__has_one_associations__test_create_bang_with_block() {
    use loco_orm_conformance::ar::assoc::w2::{Bulb, WCar};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let car = WCar::new()
        .set(WCar::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bulb = car
        .assoc(WCar::bulb)
        .create(Bulb::new().set(Bulb::color, "Red"))
        .on(&tx)
        .await
        .unwrap();
    check("L706", &bulb.color);
}

/// `pirate.becomes(DestructivePirate).create_dependent_ship` fails validation, and the existing
/// ship is destroyed all the same (`dependent: :destroy` runs before the failure is known).
#[tokio::test]
async fn associations__has_one_associations__test_creation_failure_replaces_existing_with_dependent_option(
) {
    use loco_orm_conformance::ar::assoc::t3::{DependentShip, DestructivePirate};
    let cx = Cx::new(&["pirates", "ships", "parrots"]).await;
    let tx = cx.tx().await;
    let pirate =
        DestructivePirate::find(Id::new(loco_orm_conformance::fixtures::pirates::BLACKBEARD))
            .on(&tx)
            .await
            .unwrap();
    let original = pirate
        .related(DestructivePirate::dependent_ship)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let created = pirate
        .assoc(DestructivePirate::dependent_ship)
        .create(DependentShip::new())
        .on(&tx)
        .await;
    // `new_ship.new_record?`: no row was stored for the pirate.
    let ship = pirate.related(DestructivePirate::dependent_ship);
    check("L605", &!ship.exists().on(&tx).await.unwrap());
    check(
        "L606",
        &matches!(created, Err(loco_orm::Error::Validation(_))),
    );
    check(
        "L607",
        &DependentShip::find(original.id).on(&tx).await.is_err(),
    );
}

/// `Club.create(name: "1000 Oaks")` with a membership.
async fn club_with_membership(tx: &loco_orm::Db) -> EClub {
    let club = EClub::new()
        .set(EClub::name, "1000 Oaks")
        .create()
        .on(tx)
        .await
        .unwrap();
    club.assoc(EClub::membership)
        .create(EMembership::new())
        .on(tx)
        .await
        .unwrap();
    club
}

// ---- unit DT (D235): `async_load_target` ---------------------------------------------------------

#[tokio::test]
async fn associations__has_one_associations__test_async_load_has_one() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let firm = Company::find(1).on(db).await.unwrap();
    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let seen = std::sync::Arc::clone(&events);
    db.on_statement(move |event| {
        if event.operation() == loco_orm::Operation::Select
            && event.sql().contains("\"accounts\"")
            && let Ok(mut list) = seen.lock()
        {
            list.push(event.is_async());
        }
    });
    let mut loading = firm
        .related(Company::account)
        .load_async()
        .on(db)
        .await
        .unwrap();
    loading.get().await.unwrap();
    let (account, sql) =
        capture(async { loading.get().await.map(|rows| rows.first().cloned()) }).await;
    check("L1042", &sql.statements.len());
    let account = account.unwrap();
    check("L1042/0:assert_equal", &account.as_ref().map(AsRails));
    check(
        "L1042/2:assert_equal",
        &account.as_ref().and_then(|a| a.credit_limit),
    );
    let seen = events.lock().map(|list| list.clone()).unwrap_or_default();
    check("L1047", &seen.len());
    check("L1048", &seen.first().copied());
}

#[tokio::test]
async fn associations__has_one_associations__test_has_one_with_touch_option_on_create() {
    // On a pool: the save opens its own transaction, which Rails counts.
    let cx = Cx::isolated(&[]).await;
    // `Club.create(name: "1000 Oaks", membership_attributes: { favorite: true })`: the two inserts, then the
    // queued touch of the membership, sent when the save ends.
    let club = Graph::create(EClub::new().set(EClub::name, "1000 Oaks")).has_one(
        EClub::membership,
        EMembership::new().set(EMembership::favorite, true),
    );
    let (saved, sql, control) = capture_counted(club.save().on(cx.db())).await;
    saved.unwrap();
    check("L808", &(sql.statements.len() + control));
}

// A value has no inverse slot to go stale, so "clearing clears the inverse" is read back through
// the query: after the clear neither side finds the other, and a later update of the owner does
// not bring the link back.
#[tokio::test]
async fn associations__has_one_associations__test_clearing_an_association_clears_the_associations_inverse(
) {
    use loco_orm_conformance::ar::assoc::mp::{MpAuthor, MpPost};
    // Rails loads no `posts` fixtures for this class, so the created post is id 1.
    let cx = Cx::new(&[
        "accounts",
        "companies",
        "developers",
        "projects",
        "developers_projects",
        "authors",
        "author_addresses",
    ])
    .await;
    let tx = cx.tx().await;
    let author = MpAuthor::new()
        .set(MpAuthor::name, "Jimmy Tolkien")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = author
        .assoc(MpAuthor::post)
        .create(
            MpPost::new()
                .set(MpPost::title, "The silly medallion")
                .set(MpPost::body, ""),
        )
        .on(&tx)
        .await
        .unwrap();
    check(
        "L377",
        &author
            .related(MpAuthor::post)
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L378",
        &post.related(MpPost::author).first().on(&tx).await.unwrap(),
    );
    let post = post.assoc(MpPost::author).clear().on(&tx).await.unwrap();
    check(
        "L381",
        &post.related(MpPost::author).first().on(&tx).await.unwrap(),
    );
    author
        .change()
        .set(MpAuthor::name, "J.R.R. Tolkien")
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L384",
        &post.related(MpPost::author).first().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_one_associations__test_finding_with_interpolated_condition() {
    use loco_orm_conformance::ar::assoc::Client;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::query().first().on(&tx).await.unwrap().unwrap();
    let superior = firm
        .assoc(Company::clients)
        .create(Client::new().set(Client::name, "SuperiorCo"))
        .on(&tx)
        .await
        .unwrap();
    superior
        .change()
        .set(Client::rating, 10)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let found = firm
        .related(Company::clients_with_interpolated_conditions)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check("L513", &found.and_then(|c| c.rating));
}

// ---- unit XI (D2809): build/reload/reset on the owner ------------------------------------------------------

/// `firm.build_account("credit_limit" => 1000)`, saved: `firm.account` is that account (`:316`).
#[tokio::test]
async fn associations__has_one_associations__test_successful_build_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::new()
        .set(Company::type_, "Firm")
        .set(Company::name, "GlobalMegaCorp")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let account = firm
        .assoc(Company::account)
        .build(Account::new().set(Account::credit_limit, 1000))
        .create()
        .on(&tx)
        .await;
    check_held("L315", &["assert"], account.is_ok());
    let found = firm
        .related(Company::account)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_sequence_ids("L316", &found.as_ref().map(AsRails), "id");
}

/// `firm.build_account` on a firm that is not saved sends nothing (`:321`): the build is a shape, written by nobody.
#[tokio::test]
async fn associations__has_one_associations__test_build_association_dont_create_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    let (_, sql) = capture(async {
        Graph::create(Company::new().set(Company::type_, "Firm"))
            .has_one(Company::account, Account::new())
    })
    .await;
    check("L321", &sql.statements.len());
}

/// `odegy.account` stays what it was read as until `reload_account`, which is one statement and
/// reads the update (`:426`-`:432`). The record read with its account is the cached association.
#[tokio::test]
async fn associations__has_one_associations__test_reload_association() {
    use loco_orm_conformance::fixtures::companies::ODEGY;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let odegy = Company::query()
        .filter(Company::id.eq(Id::new(ODEGY)))
        .includes(Company::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L426", &odegy.account().map(|a| a.credit_limit));
    let id = odegy.account().unwrap().id;
    Account::filter(Account::id.eq(id))
        .change()
        .set(Account::credit_limit, 80)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    check("L428", &odegy.account().map(|a| a.credit_limit));
    let model = Company::find(ODEGY).on(&tx).await.unwrap();
    let (fresh, sql) = capture(model.assoc(Company::account).reload().on(&tx)).await;
    check("L430", &sql.statements.len());
    fresh.unwrap().unwrap();
    // The company that holds the account read after the change.
    let odegy = Company::query()
        .includes(Company::account)
        .preload_onto(vec![model])
        .on(&tx)
        .await
        .unwrap()
        .remove(0);
    let (limit, none) = capture(async { odegy.account().map(|a| a.credit_limit) }).await;
    check("L431", &none.statements.len());
    check("L432", &limit);
}

/// `reset_account` sends nothing; the next `odegy.account` is one statement and reads the update (`:465`-`:468`).
#[tokio::test]
async fn associations__has_one_associations__test_reset_association() {
    use loco_orm_conformance::fixtures::companies::ODEGY;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let odegy = Company::query()
        .filter(Company::id.eq(Id::new(ODEGY)))
        .includes(Company::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L461", &odegy.account().map(|a| a.credit_limit));
    let id = odegy.account().unwrap().id;
    Account::filter(Account::id.eq(id))
        .change()
        .set(Account::credit_limit, 80)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    check("L463", &odegy.account().map(|a| a.credit_limit));
    let model = Company::find(ODEGY).on(&tx).await.unwrap();
    let (_, sql) = capture(async { model.assoc(Company::account).reset(&tx) }).await;
    check_held("L465", &["assert_no_queries"], sql.statements.is_empty());
    let (read, sql) = capture(model.related(Company::account).first().on(&tx)).await;
    check("L467", &sql.statements.len());
    check("L468", &read.unwrap().unwrap().credit_limit);
}

// ---- unit XI (D2810): assignment failures and nil caching --------------------------------------------------

use loco_orm_conformance::ar::assoc::xi::{XiPirate as Pirate, XiShip as Ship};

/// The error says what is wrong with the ship that was not saved.
fn name_is_blank(result: &Result<Ship>) {
    let errors = result.as_ref().err().and_then(loco_orm::Error::validation);
    if errors.is_none_or(|e| e.on(Ship::name).is_empty()) {
        panic!("the error names the missing name: {result:?}");
    }
}

/// `pirate.ship = Ship.new` (no name): `RecordNotSaved`; the pirate keeps no ship and the new record no pirate (`:614`-`:621`).
#[tokio::test]
async fn associations__has_one_associations__test_creation_failure_due_to_new_record_should_raise_error(
) {
    use loco_orm_conformance::fixtures::pirates::REDBEARD;
    let cx = Cx::new(&["pirates", "ships", "parrots"]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::find(REDBEARD).on(&tx).await.unwrap();
    let result = pirate
        .assoc(Pirate::ship)
        .set_new(Ship::new())
        .on(&tx)
        .await;
    check_err("L614", &result);
    check(
        "L618",
        &result.as_ref().err().map(std::string::ToString::to_string),
    );
    name_is_blank(&result);
    unchecked(
        "L619",
        &["assert_equal"],
        "an error holds why the record was not saved, not the record",
    );
    check(
        "L620",
        &pirate
            .related(Pirate::ship)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .map(|s| s.id),
    );
    unchecked(
        "L621",
        &["assert_nil"],
        "a new record is given away with the assignment, so there is none left to change",
    );
}

/// The existing ship fails to save once its key is nil: the swap raises and the old ship stays (`:629`-`:637`).
#[tokio::test]
async fn associations__has_one_associations__test_replacement_failure_due_to_existing_record_should_raise_error(
) {
    use loco_orm_conformance::fixtures::pirates::BLACKBEARD;
    use loco_orm_conformance::fixtures::ships::INTERCEPTOR;
    let cx = Cx::new(&["pirates", "ships", "parrots"]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::find(BLACKBEARD).on(&tx).await.unwrap();
    let ship = pirate.related(Pirate::ship).first().on(&tx).await;
    // `pirate.ship.name = nil`, on the ship the pirate holds.
    let mut ship = ship.unwrap().unwrap();
    ship.name = None;
    check_held(
        "L628",
        &["refute_predicate"],
        ship.valid_without_queries().is_err(),
    );
    let interceptor = Ship::find(Id::new(INTERCEPTOR)).on(&tx).await.unwrap();
    let result = pirate
        .assoc(Pirate::ship)
        .set_over(Some(&ship), &interceptor)
        .on(&tx)
        .await;
    check_err("L629", &result);
    let after = pirate.related(Pirate::ship).first().on(&tx).await.unwrap();
    check_held(
        "L633",
        &["assert_equal"],
        after.as_ref().is_some_and(|s| s.id == ship.id),
    );
    check("L634", &after.as_ref().and_then(|s| s.pirate_id));
    check(
        "L635",
        &result.as_ref().err().map(std::string::ToString::to_string),
    );
    name_is_blank(&result);
    unchecked(
        "L637",
        &["assert_equal"],
        "an error holds why the record was not saved, not the record",
    );
}

/// A new ship without a name replaces `black_pearl`: `RecordNotSaved`, and `black_pearl` is still the pirate's (`:644`-`:653`).
#[tokio::test]
async fn associations__has_one_associations__test_replacement_failure_due_to_new_record_should_raise_error(
) {
    use loco_orm_conformance::fixtures::pirates::BLACKBEARD;
    use loco_orm_conformance::fixtures::ships::BLACK_PEARL;
    let cx = Cx::new(&["pirates", "ships", "parrots"]).await;
    let tx = cx.tx().await;
    let pirate = Pirate::find(BLACKBEARD).on(&tx).await.unwrap();
    let result = pirate
        .assoc(Pirate::ship)
        .set_new(Ship::new())
        .on(&tx)
        .await;
    check_err("L644", &result);
    check(
        "L648",
        &result.as_ref().err().map(std::string::ToString::to_string),
    );
    name_is_blank(&result);
    unchecked(
        "L649",
        &["assert_equal"],
        "an error holds why the record was not saved, not the record",
    );
    let ship = pirate.related(Pirate::ship).first().on(&tx).await.unwrap();
    check("L650", &ship);
    check("L651", &ship.as_ref().and_then(|s| s.pirate_id));
    check(
        "L652",
        &Ship::find(Id::new(BLACK_PEARL))
            .on(&tx)
            .await
            .unwrap()
            .pirate_id,
    );
    unchecked(
        "L653",
        &["assert_nil"],
        "a new record is given away with the assignment, so there is none left to change",
    );
}

/// `firm.account` of a firm with none: one statement the first time, none once the nil is loaded, and none for `includes(:account)` (`:62`-`:66`).
#[tokio::test]
#[allow(
    clippy::needless_for_each,
    reason = "the closure mirrors the Rails each block; test code"
)]
async fn associations__has_one_associations__test_has_one_cache_nils() {
    use loco_orm_conformance::fixtures::companies::ANOTHER_FIRM;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(ANOTHER_FIRM).on(&tx).await.unwrap();
    let (account, sql) = capture(firm.related(Company::account).first().on(&tx)).await;
    check("L62/0:assert_nil", &account.unwrap().map(|a| a.id));
    check("L62", &sql.statements.len());
    let loaded = Company::query()
        .filter(Company::id.eq(Id::new(ANOTHER_FIRM)))
        .includes(Company::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let (nil, sql) = capture(async { loaded.account().is_none() }).await;
    check_held(
        "L63",
        &["assert_no_queries"],
        nil && sql.statements.is_empty(),
    );
    let firms = Company::query()
        .filter(Company::type_.eq("Firm"))
        .includes(Company::account)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ((), sql) = capture(async {
        firms.iter().for_each(|f| {
            let _ = f.account();
        });
    })
    .await;
    check_held("L66", &["assert_no_queries"], sql.statements.is_empty());
}

/// `company.account = company.account`: the account already there is given back, nothing raises and it stays.
#[tokio::test]
async fn associations__has_one_associations__test_proxy_assignment() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = WFirm::find(1).on(&tx).await.unwrap();
    let account = company
        .related(WFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let assigned = company
        .assoc(WFirm::account)
        .set(&account)
        .on(&tx)
        .await
        .unwrap();
    let held = company
        .related(WFirm::account)
        .first()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L104",
        &held
            .is_some_and(|h| h.id == assigned.id)
            .then_some(AsRails(&assigned)),
    );
}
