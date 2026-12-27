//! `inheritance_test.rb` (D116).
//!
//! Single-table inheritance is typed: a subtype is its own model over the table with its
//! `type IN (..)` condition (`Firm::query()`), and Rails' `Company.find(1)` answering a
//! `Firm` is the closed family `AnyCompany::find`. `assert_kind_of Firm, x` records the class,
//! so a port checks the family variant (or the model's own name for `Firm.find`).
//!
//! The SQL is not compared: Rails' `IN (..)` lists hold every loaded descendant class, which
//! the closed enums here do not mirror, and loco-orm's counts are `CAST`.

use loco_orm_conformance::ar::assoc::t2::{
    AnyCompany, AnyVegetable, Cabbage, Client, Company, Cucumber, Firm, Vegetable, VegetableKind,
};
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

/// `fixtures :companies, ... :vegetables` (`inheritance_test.rb:38`).
const FIXTURES: &[&str] = &["companies", "vegetables"];

/// `assert_kind_of K, record` for a record read through its own model: the class is the
/// model's name.
fn class<M: Model>(found: &Result<M>) -> Value {
    match found {
        Ok(_) => json!({ "__class": M::NAME }),
        Err(e) => loco_orm_conformance::ser::error_value(e),
    }
}

/// `assert_kind_of K, relation.first`: a class, or `nil`.
fn class_or_nil<M: Model>(found: &Result<Option<M>>) -> Value {
    match found {
        Ok(Some(_)) => json!({ "__class": M::NAME }),
        Ok(None) => Value::Null,
        Err(e) => loco_orm_conformance::ser::error_value(e),
    }
}

/// The stored class name of a discriminator, `nil` for a base row.
#[allow(
    clippy::single_option_map,
    reason = "mirrors Rails' nil-able discriminator argument"
)]
fn stored(kind: Option<VegetableKind>) -> Option<&'static str> {
    kind.map(|k| loco_orm::__private::DbEnum::as_db(&k))
}

const fn company(id: i64) -> Id<Company> {
    Id::new(id)
}

const fn vegetable(id: i64) -> Id<Vegetable> {
    Id::new(id)
}

#[tokio::test]
async fn inheritance__test_inheritance_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L204", &AnyCompany::find(company(1)).on(&tx).await);
    check("L205", &class(&Firm::find(Id::new(1)).on(&tx).await));
    check("L206", &AnyCompany::find(company(2)).on(&tx).await);
    check("L207", &class(&Client::find(Id::new(2)).on(&tx).await));
}

#[tokio::test]
async fn inheritance__test_alt_inheritance_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L211", &AnyVegetable::find(vegetable(1)).on(&tx).await);
    check("L212", &class(&Cucumber::find(Id::new(1)).on(&tx).await));
    check("L213", &AnyVegetable::find(vegetable(2)).on(&tx).await);
    check("L214", &class(&Cabbage::find(Id::new(2)).on(&tx).await));
}

#[tokio::test]
async fn inheritance__test_alt_becomes_works_with_sti() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let found = Vegetable::find(vegetable(1)).on(&tx).await.unwrap();
    // `assert_kind_of Vegetable, vegetable` records the row's own class, a Cucumber.
    check("L219", &AnyVegetable::from_base(found.clone()));
    check("L221", &class(&found.becomes::<Cabbage>()));
}

#[tokio::test]
async fn inheritance__test_alt_becomes_bang_resets_inheritance_type_column() {
    // `becomes!` changes the record it is called on too; `becomes_as` answers a new one and leaves the old
    // as it was, so the type is read from the answer.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let pepper = Vegetable::new()
        .set(Vegetable::name, "Red Pepper")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L242", &stored(pepper.custom_type));
    let cabbage: Cabbage = pepper.becomes_as().unwrap();
    check("L245", &stored(Some(cabbage.custom_type)));
    // `becomes!(Vegetable)`: the base class has no type, so the column is cleared.
    let back: Vegetable = cabbage.becomes_as().unwrap();
    check("L248", &stored(back.custom_type));
}

#[tokio::test]
async fn inheritance__test_inheritance_find_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let companies = AnyCompany::all(Company::query().order(Company::id.asc()))
        .on(&tx)
        .await
        .unwrap();
    check("L253", &companies[0]);
    check("L254", &companies[1]);
}

#[tokio::test]
async fn inheritance__test_alt_inheritance_find_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = AnyVegetable::all(Vegetable::query().order(Vegetable::id.asc()))
        .on(&tx)
        .await
        .unwrap();
    check("L259", &all[0]);
    check("L260", &all[1]);
}

#[tokio::test]
async fn inheritance__test_inheritance_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::new()
        .set(Firm::name, "Next Angle")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L269",
        &AnyCompany::find(company(firm.id.into_inner()))
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn inheritance__test_alt_inheritance_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cabbage = Cabbage::new()
        .set(Cabbage::name, "Savoy")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L277",
        &AnyVegetable::find(vegetable(cabbage.id.into_inner()))
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn inheritance__test_inheritance_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L391", &Company::query().count().on(&tx).await);
    check("L392", &Firm::query().count().on(&tx).await);
    check("L393", &Client::query().count().on(&tx).await);
}

#[tokio::test]
async fn inheritance__test_alt_inheritance_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check("L397", &Vegetable::query().count().on(&tx).await);
    check("L398", &Cucumber::query().count().on(&tx).await);
    check("L399", &Cabbage::query().count().on(&tx).await);
}

#[tokio::test]
async fn inheritance__test_finding_incorrect_type_data() {
    use loco_orm_conformance::ar::mi::MiMetaFirm;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check_err("L403", &MiMetaFirm::find(Id::new(2)).on(&tx).await);
    check("L404", &MiMetaFirm::find(Id::new(1)).on(&tx).await);
}

#[tokio::test]
async fn inheritance__test_alt_finding_incorrect_type_data() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check_err("L408", &Cucumber::find(Id::new(2)).on(&tx).await);
    check("L409", &Cucumber::find(Id::new(1)).on(&tx).await);
}

#[tokio::test]
async fn inheritance__test_update_all_within_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `update_all "name = '..'"` is a typed `change()`; the `type IN (..)` condition of
    // `Client` is what keeps the firms out.
    Client::query()
        .change()
        .set(Client::name, "I am a client")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let first = Client::query().first().on(&tx).await;
    check("L414", &first.map(|c| c.and_then(|c| c.name)));
    let firms = Firm::query().order(Firm::id.asc()).all().on(&tx).await;
    check(
        "L416",
        &firms.map(|f| f.into_iter().next().and_then(|f| f.name)),
    );
}

#[tokio::test]
async fn inheritance__test_alt_update_all_within_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Cabbage::query()
        .change()
        .set(Cabbage::name, "the cabbage")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let first = Cabbage::query().first().on(&tx).await;
    check("L421", &first.map(|c| c.and_then(|c| c.name)));
    let mut names: Vec<Option<String>> = Cucumber::query()
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect();
    names.dedup();
    check("L422", &names);
}

#[tokio::test]
async fn inheritance__test_destroy_all_within_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Client::destroy_all().on(&tx).await.unwrap();
    check("L427", &Client::query().count().on(&tx).await);
    check("L428", &Firm::query().count().on(&tx).await);
}

#[tokio::test]
async fn inheritance__test_alt_destroy_all_within_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    Cabbage::destroy_all().on(&tx).await.unwrap();
    check("L433", &Cabbage::query().count().on(&tx).await);
    check("L434", &Cucumber::query().count().on(&tx).await);
}

#[tokio::test]
async fn inheritance__test_find_first_within_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let any = Company::query()
        .filter(Company::name.eq("37signals"))
        .first()
        .on(&tx)
        .await
        .map(|row| row.map(AnyCompany::from_base).transpose())
        .and_then(|r| r);
    check("L438", &any);
    let firm = Firm::query()
        .filter(Firm::name.eq("37signals"))
        .first()
        .on(&tx)
        .await;
    check("L439", &class_or_nil(&firm));
    let client = Client::query()
        .filter(Client::name.eq("37signals"))
        .first()
        .on(&tx)
        .await;
    check("L440", &class_or_nil(&client));
}

#[tokio::test]
async fn inheritance__test_alt_find_first_within_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let any = Vegetable::query()
        .filter(Vegetable::name.eq("his cabbage"))
        .first()
        .on(&tx)
        .await
        .map(|row| row.map(AnyVegetable::from_base).transpose())
        .and_then(|r| r);
    check("L444", &any);
    let cabbage = Cabbage::query()
        .filter(Cabbage::name.eq("his cabbage"))
        .first()
        .on(&tx)
        .await;
    check("L445", &class_or_nil(&cabbage));
    let cucumber = Cucumber::query()
        .filter(Cucumber::name.eq("his cabbage"))
        .first()
        .on(&tx)
        .await;
    check("L446", &class_or_nil(&cucumber));
}

#[tokio::test]
async fn inheritance__test_a_bad_type_column() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A discriminator outside the closed set is a typed error, never a panic.
    loco_orm::raw::execute(
        "INSERT INTO companies (id, type, name) VALUES(100, 'bad_class!', 'Not happening')",
    )
    .run()
    .on(&tx)
    .await
    .unwrap();
    check_err("L200", &AnyCompany::find(company(100)).on(&tx).await);
}
