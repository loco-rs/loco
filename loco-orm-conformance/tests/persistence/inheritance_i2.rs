//! `inheritance_test.rb`, the rows D116 deferred (D165). The rows that need a class registry or a
//! runtime `type:` string are `na(R17)` in the manifest; `new(type: "Nope")` is a compile-fail
//! row (an unknown kind is not a variant); the rest are here.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::en::EnSelectedMembership;
use loco_orm_conformance::ar::assoc::i2::{
    Account, ProductType, RedCabbage, ShopProduct, SpecialSubscriber,
};
use loco_orm_conformance::ar::assoc::t2::{
    AnyCompany, Cabbage, Client, Company, Firm, GreenCabbage, KingCole, SpecialClient, Vegetable,
    NamespacedCompany, VerySpecialClient, WhichCompany,
};
use loco_orm_conformance::oracle::{known_gap, Dialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use serde_json::{json, Value};

loco_orm::alias!(
    /// Rails' `firms_accounts`: the second read of `companies` in `joins(account: :firm)`.
    pub FirmsAccounts = Company as "firms_accounts"
);

fn gap(slug: &str) -> bool {
    known_gap(Dialect::Sqlite, slug) || known_gap(Dialect::Postgres, slug)
}

/// `assert_equal Firm, firm.class`: the class of the row the model read or wrote.
fn class<M: Model>(_row: &M) -> Value {
    json!({ "__class": M::NAME })
}

/// `fixtures :companies, :projects, :subscribers, :accounts, :vegetables, :memberships`
/// (`inheritance_test.rb:38`).
const FIXTURES: &[&str] = &[
    "companies",
    "projects",
    "subscribers",
    "accounts",
    "vegetables",
    "memberships",
];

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
        plain.contains("companies.id = ?")
            || plain.contains("companies.id = 1")
            || plain.contains("companies.id IN")
    });
    check("L481", &(!hit).then(|| "no statement matched".to_owned()));
}

#[tokio::test]
async fn inheritance__test_inherits_custom_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    // `Subscriber.primary_key == SpecialSubscriber.primary_key`: both are keyed on `nick`.
    check("L487", &<SpecialSubscriber as Keyed>::KEY_COLUMN);
}

#[tokio::test]
async fn inheritance__test_inheritance_without_mapping() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = SpecialSubscriber::find("webster132".to_owned(), &tx).await;
    check(
        "L491",
        &serde_json::json!({ "__class": found.as_ref().map(|_| "SpecialSubscriber").unwrap_or("error") }),
    );
    let made = SpecialSubscriber::new()
        .nick("roger".to_owned())
        .name("And breaaaaathe!")
        .create(&tx)
        .await;
    check("L492", &made.is_ok());
}

#[tokio::test]
async fn inheritance__test_class_with_blank_sti_name() {
    use loco_orm_conformance::ar::mi::MiBlankCompany;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `company = Company.first; company = company.dup; company.update!(type: "  ")`
    let first = MiBlankCompany::query()
        .order_by(MiBlankCompany::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let dup = MiBlankCompany::new()
        .type_("  ")
        .firm_id(first.firm_id)
        .name(first.name.clone())
        .create(&tx)
        .await
        .unwrap();
    let found = MiBlankCompany::find(dup.id, &tx).await.unwrap();
    check("L51", &found.type_);
}

#[tokio::test]
async fn inheritance__test_becomes_and_change_tracking_for_inheritance_columns() {
    use loco_orm::__private::DbEnum;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `cucumber = Vegetable.find(1); cabbage = cucumber.becomes!(Cabbage)`
    let cucumber = Vegetable::find(Id::new(1), &tx).await.unwrap();
    let cabbage = cucumber.becomes_as_changes::<Cabbage>().unwrap();
    // `cabbage.custom_type_change`
    let (was, now) = cabbage.attribute_change(Cabbage::custom_type).unwrap();
    check(
        "L237",
        &[was.unwrap().as_db(), now.unwrap().as_db()].to_vec(),
    );
}

/// A `companies` record as Rails prints it: the `metadata` attribute no column backs is `nil`.
fn company_record(row: &impl Ser) -> Value {
    let mut v = row.ser();
    v["attributes"]["metadata"] = Value::Null;
    v
}

/// A `companies` row as the class Rails instantiates for its `type`.
fn any_company_record(row: AnyCompany) -> Value {
    match row {
        AnyCompany::Company(r) => company_record(&r),
        AnyCompany::Firm(r) => company_record(&r),
        AnyCompany::DependentFirm(r) => company_record(&r),
        AnyCompany::ExclusivelyDependentFirm(r) => company_record(&r),
        AnyCompany::Client(r) => company_record(&r),
        AnyCompany::SpecialClient(r) => company_record(&r),
        AnyCompany::VerySpecialClient(r) => company_record(&r),
        AnyCompany::NamespacedCompany(r) => company_record(&r),
    }
}

#[tokio::test]
async fn inheritance__test_complex_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let very_special = VerySpecialClient::new()
        .name("veryspecial")
        .create(&tx)
        .await
        .unwrap();
    // Each ancestor reads the one row, and `assert_equal record, found` compares the record.
    let by = VerySpecialClient::query()
        .filter(VerySpecialClient::name.eq("veryspecial"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L451", &company_record(&by));
    let by = SpecialClient::query()
        .filter(SpecialClient::name.eq("veryspecial"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L452", &company_record(&by));
    let by = Company::query()
        .filter(Company::name.eq("veryspecial"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L453", &company_record(&by));
    let by = Client::query()
        .filter(Client::name.eq("veryspecial"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L454", &company_record(&by));
    check(
        "L455",
        &Client::query()
            .filter(Client::name.eq("Summit"))
            .all(&tx)
            .await
            .unwrap()
            .len(),
    );
    let found = Client::find(Id::new(very_special.id.into_inner()), &tx)
        .await
        .unwrap();
    check("L456", &company_record(&found));
}

#[tokio::test]
async fn inheritance__test_alt_complex_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let king_cole = KingCole::new()
        .name("uniform heads")
        .create(&tx)
        .await
        .unwrap();
    let by = KingCole::query()
        .filter(KingCole::name.eq("uniform heads"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L461", &by);
    let by = GreenCabbage::query()
        .filter(GreenCabbage::name.eq("uniform heads"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L462", &by);
    let by = Cabbage::query()
        .filter(Cabbage::name.eq("uniform heads"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L463", &by);
    let by = Vegetable::query()
        .filter(Vegetable::name.eq("uniform heads"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L464", &by);
    check(
        "L465",
        &Cabbage::query()
            .filter(Cabbage::name.eq("his cabbage"))
            .all(&tx)
            .await
            .unwrap()
            .len(),
    );
    let found = Cabbage::find(Id::new(king_cole.id.into_inner()), &tx)
        .await
        .unwrap();
    check("L466", &found);
}

#[tokio::test]
async fn inheritance__test_scope_inherited_properly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `scope :of_first_firm, -> { joins(account: :firm).where("companies.id": 1) }` is declared
    // on `Company` and inherited by `Client`: here one condition each model's query applies.
    let companies: Vec<Value> = Company::query()
        .join_on::<Account, _, _>(Account::firm_id.eq(Company::id))
        .join_as::<FirmsAccounts, _, _>(FirmsAccounts::col(Company::id).eq(Account::firm_id))
        .filter(Company::id.eq(Id::new(1)))
        .all(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|c| any_company_record(AnyCompany::from_base(c).unwrap()))
        .collect();
    check("L496", &companies);
    let clients: Vec<Value> = Client::query()
        .join_on::<Account, _, _>(
            Account::id
                .raw()
                .eq(loco_orm::sql::cast::<i64, _>(Client::account_id)),
        )
        .join_as::<FirmsAccounts, _, _>(FirmsAccounts::col(Company::id).eq(Account::firm_id))
        .filter(Client::id.eq(Id::new(1)))
        .all(&tx)
        .await
        .unwrap()
        .iter()
        .map(company_record)
        .collect();
    check("L497", &clients);
}

#[tokio::test]
async fn inheritance__test_inheritance_with_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `SelectedMembership`'s default scope is `select("'1' as foo")`: `count(:all)` ignores the
    // select list, so what is counted is the integer-discriminated subtype's rows.
    check("L501", &EnSelectedMembership::query().count(&tx).await);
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

// `Company.new(type: "Firm")` is `Firm::new()`: the kind is the model, and the class of a draft is
// the model that wrote it, so each row creates the record and reads its class.

#[tokio::test]
async fn inheritance__test_inheritance_new_with_default_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L282", &class(&Company::new().create(&tx).await.unwrap()));
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_base_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `type: "Company"` is the base's own kind: no discriminator.
    check("L287", &class(&Company::new().create(&tx).await.unwrap()));
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L292",
        &class(
            &Firm::new()
                .type_(WhichCompany::Firm)
                .create(&tx)
                .await
                .unwrap(),
        ),
    );
}

#[tokio::test]
async fn inheritance__test_where_new_with_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `where(type: "Firm").new` is the subtype's own create: it writes its kind.
    check("L297", &class(&Firm::new().create(&tx).await.unwrap()));
}

#[tokio::test]
async fn inheritance__test_where_create_with_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L302",
        &class(&Firm::new().name("Basecamp").create(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn inheritance__test_where_create_bang_with_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L307",
        &class(&Firm::new().name("Basecamp").create(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn inheritance__test_sti_type_from_attributes_disabled_in_non_sti_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let phone = ProductType::new().name("Phone").create(&tx).await.unwrap();
    let saved = ShopProduct::new().type_id(phone.id).create(&tx).await;
    check("L541", &saved.is_ok());
}

#[tokio::test]
async fn inheritance__test_different_namespace_subclass_should_load_correctly_with_store_full_sti_class_option(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `with_store_full_sti_class`: the stored `type` is the full `Namespaced::Company`.
    let item = NamespacedCompany::new()
        .name("Wolverine 2")
        .create(&tx)
        .await
        .unwrap();
    // `Company.find(item.id)` answers the namespaced class; so does `Namespaced::Company.find`.
    let base = Company::find(Id::new(item.id.into_inner()), &tx).await.unwrap();
    check("L119", &any_company_record(AnyCompany::from_base(base).unwrap()));
    let sub = NamespacedCompany::find(item.id, &tx).await.unwrap();
    check("L120", &company_record(&sub));
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_subclass_as_default() {
    if gap("sti-default-kind") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_subclass_as_default_2() {
    if gap("sti-default-kind") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
}
