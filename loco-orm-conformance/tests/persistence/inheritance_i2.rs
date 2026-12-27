//! `inheritance_test.rb`, the rows D116 deferred (D165). The rows that need a class registry or a
//! runtime `type:` string are `na(R17)` in the manifest; `new(type: "Nope")` is a compile-fail
//! row (an unknown kind is not a variant); the rest are here.
#![allow(non_snake_case)]

use loco_orm_conformance::ar::assoc::en::MembershipKind;
use loco_orm_conformance::ar::assoc::i2::{
    Account, ProductType, RedCabbage, ShopProduct, SpecialSubscriber,
};
use loco_orm_conformance::ar::assoc::t2::{
    AnyCompany, Cabbage, Client, Company, Firm, GreenCabbage, KingCole, NamespacedCompany,
    SpecialClient, Vegetable, VerySpecialClient, WhichCompany,
};
use loco_orm_conformance::oracle::{check_match, Dialect as OracleDialect};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use serde_json::{json, Value};

/// `assert_equal Firm, firm.class`: the class of the row the model read or wrote.
fn class<M: Model>(_row: &M) -> Value {
    json!({ "__class": M::NAME })
}

/// The class of an unsaved company: a value of the base type holds the kind, which says what a find will answer.
fn class_of_new(company: &loco_orm::write::Built<Company>) -> Value {
    use loco_orm::types::DbEnum as _;
    let kind = company.get(Company::type_);
    json!({ "__class": kind.map_or("Company", |kind| kind.as_db()) })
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
    // `includes(:firm)` is `.includes(Account::firm)`; a loaded accessor is a compile-time fact (R01).
    let account = Account::query()
        .filter(Account::id.eq(Id::new(1)))
        .includes(Account::firm)
        .first()
        .on(&tx)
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
        .includes(RedCabbage::seller)
        .first()
        .on(&tx)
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
            .includes(Account::firm)
            .first()
            .on(&tx),
    )
    .await;
    // The statement names the primary key through its table, quoted.
    let regex = if OracleDialect::current() == OracleDialect::Postgres {
        r#""companies"\."id" = (?:\$1|1)"#
    } else {
        r#""companies"\."id" = (?:\?|1)"#
    };
    let companies = sql.statements.last().unwrap();
    check_match("L481", companies, regex);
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
    let found = SpecialSubscriber::find("webster132".to_owned())
        .on(&tx)
        .await;
    check(
        "L491",
        &serde_json::json!({ "__class": found.as_ref().map_or("error", |_| "SpecialSubscriber") }),
    );
    let made = SpecialSubscriber::new()
        .set(SpecialSubscriber::nick, "roger".to_owned())
        .set(SpecialSubscriber::name, "And breaaaaathe!")
        .create()
        .on(&tx)
        .await;
    check("L492", &made.is_ok());
}

#[tokio::test]
async fn inheritance__test_class_with_blank_sti_name() {
    use loco_orm_conformance::ar::mi::MiBlankCompany;
    // The family's own `find` answers `Error::Decode` for a blank `type`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `company = Company.first; company = company.dup; company.update!(type: "  ")`
    let first = MiBlankCompany::query()
        .order(MiBlankCompany::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let dup = MiBlankCompany::new()
        .set(MiBlankCompany::type_, "  ")
        .set(MiBlankCompany::firm_id, first.firm_id)
        .set(MiBlankCompany::name, first.name.clone())
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Company.find(company.id)`: the family reads the row, and the text is the one stored.
    AnyCompany::find(dup.id.into_inner()).on(&tx).await.unwrap();
    let found = MiBlankCompany::find(dup.id).on(&tx).await.unwrap();
    check("L51", &found.type_);
}

#[tokio::test]
async fn inheritance__test_becomes_and_change_tracking_for_inheritance_columns() {
    use loco_orm::__private::DbEnum;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `cucumber = Vegetable.find(1); cabbage = cucumber.becomes!(Cabbage)`
    let cucumber = Vegetable::find(Id::new(1)).on(&tx).await.unwrap();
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
        .set(VerySpecialClient::name, "veryspecial")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // Each ancestor reads the one row, and `assert_equal record, found` compares the record.
    let by = VerySpecialClient::query()
        .filter(VerySpecialClient::name.eq("veryspecial"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L451", &company_record(&by));
    let by = SpecialClient::query()
        .filter(SpecialClient::name.eq("veryspecial"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L452", &company_record(&by));
    let by = Company::query()
        .filter(Company::name.eq("veryspecial"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L453", &company_record(&by));
    let by = Client::query()
        .filter(Client::name.eq("veryspecial"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L454", &company_record(&by));
    check(
        "L455",
        &Client::query()
            .filter(Client::name.eq("Summit"))
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
    let found = Client::find(Id::new(very_special.id.into_inner()))
        .on(&tx)
        .await
        .unwrap();
    check("L456", &company_record(&found));
}

#[tokio::test]
async fn inheritance__test_alt_complex_inheritance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let king_cole = KingCole::new()
        .set(KingCole::name, "uniform heads")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let by = KingCole::query()
        .filter(KingCole::name.eq("uniform heads"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L461", &by);
    let by = GreenCabbage::query()
        .filter(GreenCabbage::name.eq("uniform heads"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L462", &by);
    let by = Cabbage::query()
        .filter(Cabbage::name.eq("uniform heads"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L463", &by);
    let by = Vegetable::query()
        .filter(Vegetable::name.eq("uniform heads"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L464", &by);
    check(
        "L465",
        &Cabbage::query()
            .filter(Cabbage::name.eq("his cabbage"))
            .all()
            .on(&tx)
            .await
            .unwrap()
            .len(),
    );
    let found = Cabbage::find(Id::new(king_cole.id.into_inner()))
        .on(&tx)
        .await
        .unwrap();
    check("L466", &found);
}

/// `Company` with the scope the test is about.
#[model(table_name = "companies", sti(column = type_))]
pub struct ScopedCompany {
    id: Id<ScopedCompany>,
    #[column(name = "type")]
    type_: Option<WhichCompany>,
    name: Option<String>,
}

/// `Client < Company`.
#[model(
    table_name = "companies",
    sti(
        column = type_,
        kinds = [WhichCompany::Client, WhichCompany::SpecialClient, WhichCompany::VerySpecialClient],
        within = [ScopedCompany]
    )
)]
struct ScopedClient {
    id: Id<ScopedClient>,
    #[column(name = "type")]
    type_: WhichCompany,
}

/// `accounts`, whose `firm_id` is a company.
#[model(table_name = "accounts")]
struct FirmAccount {
    id: Id<FirmAccount>,
    firm_id: Option<Id<ScopedCompany>>,
}

loco_orm::alias!(
    /// Rails' `firms_accounts`: the second read of `companies` in `joins(account: :firm)`.
    pub FirmsAccounts = ScopedCompany as "firms_accounts"
);

#[scopes]
impl ScopedCompany {
    /// `scope :of_first_firm, -> { joins(account: :firm).where("companies.id": 1) }`.
    #[scope]
    pub fn of_first_firm(q: Query<ScopedCompany>) -> Query<ScopedCompany, impl Sized> {
        q.join_on::<FirmAccount, _, _>(FirmAccount::firm_id.eq(ScopedCompany::id))
            .join_as::<FirmsAccounts, _, _>(
                FirmsAccounts::col(ScopedCompany::id).eq(FirmAccount::firm_id),
            )
            .filter(ScopedCompany::id.eq(Id::new(1)))
    }
}

/// The record as `Company` answers it.
async fn whole(tx: &Transaction<'_>, row: ScopedCompany) -> Value {
    let company = Company::find(Id::new(row.id.into_inner())).on(tx).await;
    any_company_record(AnyCompany::from_base(company.unwrap()).unwrap())
}

#[tokio::test]
async fn inheritance__test_scope_inherited_properly() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut companies = Vec::new();
    for company in ScopedCompany::of_first_firm().all().on(&tx).await.unwrap() {
        companies.push(whole(&tx, company).await);
    }
    check("L496", &companies);
    // A subtype runs the scope of its base on its own rows, read as the base's.
    let clients = ScopedClient::query().widen::<ScopedCompany>();
    let mut found = Vec::new();
    for client in clients.of_first_firm().all().on(&tx).await.unwrap() {
        found.push(whole(&tx, client).await);
    }
    check("L497", &found);
}

/// `SelectedMembership < Membership`, with `default_scope { select("'1' as foo") }`.
#[model(
    table_name = "memberships",
    sti(column = type_, kinds = [MembershipKind::SelectedMembership]),
    default_scope = |q| q.narrow_select(loco_orm::sql::raw_expr::<String>("'1' as foo"))
)]
struct SelectedMembership {
    id: Id<SelectedMembership>,
    #[column(name = "type")]
    type_: MembershipKind,
}

#[tokio::test]
async fn inheritance__test_inheritance_with_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `count(:all)`, whatever is selected, is `size`.
    check("L501", &SelectedMembership::query().size().on(&tx).await);
}

// `Company.new(type: "Firm")` is `Firm::new()`: the kind is the model, and the class of a draft is
// the model that wrote it, so each row creates the record and reads its class.

#[tokio::test]
async fn inheritance__test_inheritance_new_with_default_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    check(
        "L282",
        &class(&Company::new().create().on(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_base_class() {
    let _cx = Cx::new(FIXTURES).await;
    // `type: "Company"`: the base's own kind is no kind.
    let company = Company::new().set(Company::type_, None);
    check("L287", &class_of_new(&Company::query().build(company)));
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_subclass() {
    let _cx = Cx::new(FIXTURES).await;
    let firm = Company::new().set(Company::type_, WhichCompany::Firm);
    check("L292", &class_of_new(&Company::query().build(firm)));
}

#[tokio::test]
async fn inheritance__test_where_new_with_subclass() {
    let _cx = Cx::new(FIXTURES).await;
    let firm = Company::filter(Company::type_.eq(WhichCompany::Firm)).build(Company::new());
    check("L297", &class_of_new(&firm));
}

#[tokio::test]
async fn inheritance__test_where_create_with_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::filter(Company::type_.eq(WhichCompany::Firm))
        .create(Company::new().set(Company::name, "Basecamp"))
        .on(&tx)
        .await
        .unwrap();
    check("L302", &AnyCompany::from_base(firm).unwrap());
}

#[tokio::test]
async fn inheritance__test_where_create_bang_with_subclass() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::filter(Company::type_.eq(WhichCompany::Firm))
        .create(Company::new().set(Company::name, "Basecamp"))
        .on(&tx)
        .await
        .unwrap();
    check("L307", &AnyCompany::from_base(firm).unwrap());
}

#[tokio::test]
async fn inheritance__test_sti_type_from_attributes_disabled_in_non_sti_class() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let phone = ProductType::new()
        .set(ProductType::name, "Phone")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let saved = ShopProduct::new()
        .set(ShopProduct::type_id, phone.id)
        .create()
        .on(&tx)
        .await;
    check("L541", &saved.is_ok());
}

#[tokio::test]
async fn inheritance__test_different_namespace_subclass_should_load_correctly_with_store_full_sti_class_option(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `with_store_full_sti_class`: the stored `type` is the full `Namespaced::Company`.
    let item = NamespacedCompany::new()
        .set(NamespacedCompany::name, "Wolverine 2")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Company.find(item.id)` answers the namespaced class; so does `Namespaced::Company.find`.
    let base = Company::find(Id::new(item.id.into_inner()))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L119",
        &any_company_record(AnyCompany::from_base(base).unwrap()),
    );
    let sub = NamespacedCompany::find(item.id).on(&tx).await.unwrap();
    check("L120", &company_record(&sub));
}

// `change_column_default :companies, :type, "Firm"` is the base's `sti(.., default = Kind::Firm)`:
// a new row starts as that kind unless it names one (D455). Each hierarchy here is its own model
// family over `companies`, so the default does not leak into the other rows.

/// The kinds of the `Company` whose `type` defaults to `Firm`.
#[db_enum]
pub enum DefaultedKind {
    #[stored("Firm")]
    Firm,
    #[stored("Client")]
    Client,
}

#[model(table_name = "companies", sti(column = type_, default = DefaultedKind::Firm))]
pub struct DefaultedCompany {
    pub id: Id<DefaultedCompany>,
    #[column(name = "type")]
    pub type_: Option<DefaultedKind>,
    pub firm_name: Option<String>,
}

#[model(table_name = "companies", sti(column = type_, kinds = [DefaultedKind::Firm]))]
pub struct DefaultedFirm {
    pub id: Id<DefaultedFirm>,
    #[column(name = "type")]
    pub type_: DefaultedKind,
    pub firm_name: Option<String>,
}

#[model(table_name = "companies", sti(column = type_, kinds = [DefaultedKind::Client]))]
pub struct DefaultedClient {
    pub id: Id<DefaultedClient>,
    #[column(name = "type")]
    pub type_: DefaultedKind,
    pub firm_name: Option<String>,
}

/// `Company.new` answers the class its `type` names.
#[allow(
    dead_code,
    reason = "the enum is matched on its variant; the payload rows are never read"
)]
#[sti_enum(base = DefaultedCompany, kind = DefaultedKind, column = type_)]
pub enum DefaultedAny {
    #[base]
    Company(DefaultedCompany),
    Firm(DefaultedFirm),
    Client(DefaultedClient),
}

/// `[firm.type, firm.class]` of a `DefaultedCompany` the create wrote.
fn defaulted(row: DefaultedCompany) -> (Value, Value) {
    let kind = row.type_.map(|k| loco_orm::__private::DbEnum::as_db(&k));
    let class = DefaultedAny::from_base(row)
        .unwrap()
        .kind()
        .map_or("Company", |k| loco_orm::__private::DbEnum::as_db(&k));
    (json!(kind), json!({ "__class": class }))
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_subclass_as_default() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Company.new` without arguments, and with them: the default kind either way.
    let (ty, class) = defaulted(DefaultedCompany::new().create().on(&tx).await.unwrap());
    check("L550", &ty);
    check("L551", &class);
    let (ty, class) = defaulted(
        DefaultedCompany::new()
            .set(DefaultedCompany::firm_name, "Shri Hans Plastic")
            .create()
            .on(&tx)
            .await
            .unwrap(),
    );
    check("L554", &ty);
    check("L555", &class);
    // `Client.new` is a client; `Company.new(type: "Client")` overwrites the default.
    let (ty, class) = defaulted(
        DefaultedClient::new()
            .create()
            .on(&tx)
            .await
            .unwrap()
            .becomes()
            .unwrap(),
    );
    check("L558", &ty);
    check("L559", &class);
    let (ty, class) = defaulted(
        DefaultedCompany::new()
            .set(DefaultedCompany::type_, Some(DefaultedKind::Client))
            .create()
            .on(&tx)
            .await
            .unwrap(),
    );
    check("L562", &ty);
    check("L563", &class);
}

/// The kinds of the `Company` that declares `attribute :type, default: "..Startup"`.
#[db_enum]
pub enum StartupKind {
    #[stored("InheritanceAttributeTest::Startup")]
    Startup,
    #[stored("InheritanceAttributeTest::Empire")]
    Empire,
}

#[model(table_name = "companies", sti(column = type_, default = StartupKind::Startup))]
pub struct StartupCompany {
    pub id: Id<StartupCompany>,
    #[column(name = "type")]
    pub type_: Option<StartupKind>,
}

#[model(table_name = "companies", sti(column = type_, kinds = [StartupKind::Startup]))]
pub struct Startup {
    pub id: Id<Startup>,
    #[column(name = "type")]
    pub type_: StartupKind,
}

#[model(table_name = "companies", sti(column = type_, kinds = [StartupKind::Empire]))]
pub struct Empire {
    pub id: Id<Empire>,
    #[column(name = "type")]
    pub type_: StartupKind,
}

#[allow(
    dead_code,
    reason = "the enum is matched on its variant; the payload rows are never read"
)]
#[sti_enum(base = StartupCompany, kind = StartupKind, column = type_)]
pub enum StartupAny {
    #[base]
    Company(StartupCompany),
    Startup(Startup),
    Empire(Empire),
}

fn startup(row: StartupCompany) -> (Value, Value) {
    let kind = row.type_.map(|k| loco_orm::__private::DbEnum::as_db(&k));
    let class = match StartupAny::from_base(row).unwrap().kind() {
        None => "Company",
        Some(StartupKind::Startup) => "InheritanceAttributeTest::Startup",
        Some(StartupKind::Empire) => "InheritanceAttributeTest::Empire",
    };
    (json!(kind), json!({ "__class": class }))
}

#[tokio::test]
async fn inheritance__test_inheritance_new_with_subclass_as_default_2() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `attribute :type, :string, default: "..Startup"`: `Company.new` is a startup.
    let (ty, class) = startup(StartupCompany::new().create().on(&tx).await.unwrap());
    check("L596", &ty);
    check("L597", &class);
    let (ty, class) = startup(
        StartupCompany::new()
            .set(StartupCompany::type_, Some(StartupKind::Empire))
            .create()
            .on(&tx)
            .await
            .unwrap(),
    );
    check("L600", &ty);
    check("L601", &class);
}
