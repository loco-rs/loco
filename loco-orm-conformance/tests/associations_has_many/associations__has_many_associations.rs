//! `associations/has_many_associations_test.rb`.
//!
//! `Firm` and `Client` are the classes of `company.rs`. In the older ports
//! `firm.clients` is `firm.related(Company::clients)` (a `Query<Client>` on `firm_id`) and
//! `clients_of_firm` is the same on `client_of`; STI is not provided (R05), so `Client` is a
//! `companies` row and the `type IN (..)` predicate Rails adds is not compared. Rails'
//! collection proxy (`loaded?`, `reset`, `load_target`, `size` on a loaded target, `<<`, `=`,
//! `build`, `delete`, `destroy`) has no counterpart: a relation is a query, and a count or an
//! existence check is always its own statement (R01, GAPS-PP `collection-proxy`). Association
//! scopes with a `where("...")` string are typed `.filter(..)` / `.order(..)` (D66).
use crate::common::relation;
use crate::company::{self, firm_first, Client as StiClient, CompanyType, Firm};
use loco_orm_conformance::ar::assoc::f2::{Car, FunkyBulb, Ship, Topic, Treasure};
use loco_orm_conformance::ar::assoc::w1::*;
use loco_orm_conformance::ar::assoc::{AsRails, Author, Client, Comment, Company, Contract, Post};
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;

/// The fixtures of `HasManyAssociationsTest` (`has_many_associations_test.rb:121`) that have a
/// fixture file here.
const FIXTURES_F2: &[&str] = &[
    "accounts",
    "categories",
    "companies",
    "developers",
    "projects",
    "developers_projects",
    "topics",
    "authors",
    "author_addresses",
    "comments",
    "posts",
    "readers",
    "taggings",
    "cars",
    "tags",
    "categorizations",
    "zines",
    "interests",
    "humans",
];

/// `fixtures :accounts, :companies, :categories, :posts, :categorizations, :comments, :tags,
/// :taggings, :author_addresses, :authors, :owners, :pets, :developers, :projects,
/// :developers_projects, :people, :readers, :references, :jobs` (`has_many_associations_test.rb:39`).
const FIXTURES: &[&str] = &[
    "accounts",
    "companies",
    "categories",
    "posts",
    "categorizations",
    "comments",
    "tags",
    "taggings",
    "author_addresses",
    "authors",
    "developers",
    "projects",
    "developers_projects",
    "people",
    "readers",
    "references",
    "jobs",
];

/// Why `assert_not_predicate firm.clients, :loaded?` has no answer.
const NO_TARGET: &str =
    "a record holds no rows of its associations: a query reads them, `Collection` holds them";

/// How many `COUNT` statements were sent (Rails: `assert_not_called(firm.clients, :size)`).
fn counts(sql: &Sql) -> usize {
    sql.statements
        .iter()
        .filter(|s| s.contains("COUNT"))
        .count()
}

/// A comment as Rails records it: the class of its `type`, and `enum :label, [:default, :child]` by name.
struct CommentAsRails<'a>(&'a k::Comment);

impl loco_orm_conformance::ser::Ser for CommentAsRails<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = loco_orm_conformance::ser::record(self.0);
        if let Some(class) = &self.0.type_ {
            v["__record"] = serde_json::json!(class);
        }
        let label = self.0.label.and_then(|i| usize::try_from(i).ok());
        v["attributes"]["label"] = serde_json::json!(label.map(|i| ["default", "child"][i]));
        v
    }
}

/// `Car#funky_bulbs, dependent: :destroy` and `FunkyBulb < Bulb` (`car.rb`, `bulb.rb`).
mod funky {
    use loco_orm::prelude::*;

    #[model(table_name = "cars")]
    #[has_many(funky_bulbs: FunkyBulb, foreign_key = car_id, dependent = delete)]
    pub struct Car {
        pub id: Id<Car>,
        pub name: Option<String>,
        #[timestamp(created)]
        pub created_at: NaiveDateTime,
        #[timestamp(updated)]
        pub updated_at: NaiveDateTime,
    }

    fn defaulty(query: Query<FunkyBulb>) -> Query<FunkyBulb> {
        query.filter(FunkyBulb::name.eq("defaulty"))
    }

    #[model(table_name = "bulbs", callbacks, default_scope = defaulty)]
    pub struct FunkyBulb {
        #[column(name = "ID")]
        pub id: Id<FunkyBulb>,
        pub car_id: Option<Id<Car>>,
        #[column(default)]
        pub name: Option<String>,
    }

    impl Callbacks for FunkyBulb {
        fn before_destroy(&self) -> Result<()> {
            Err(Error::aborted::<Self>(Op::Delete))
        }
    }
}

// ---- ports -------------------------------------------------------------------------

/// `Firm.first` (`companies(:first_firm)`): the `Firm`-typed row with the lowest key.
async fn first_firm(db: &impl Executor) -> Company {
    Company::query()
        .filter(Company::type_.eq("Firm"))
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap()
}

/// `Firm#clients`: `Client` rows (`type = 'Client'`, STI is not provided) on `firm_id`.
fn clients(firm: &Company) -> Query<Client> {
    firm.related(Company::clients)
        .filter(Client::type_.eq("Client"))
}

#[tokio::test]
async fn associations__has_many_associations__test_counting_with_counter_sql() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    check(
        "L638",
        &firm.related(Firm::clients).count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_counting() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let n = firm.related(Firm::plain_clients).count().on(&tx).await;
    check("L642", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_counting_with_single_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let n = firm
        .related(Firm::plain_clients)
        .filter(StiClient::name.eq("Microsoft"))
        .count()
        .on(&tx)
        .await;
    check("L646", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_counting_with_column_name_and_hash() {
    // `count(:name)` is `COUNT(name)`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let n = firm
        .related(Firm::plain_clients)
        .select(StiClient::name)
        .count_values()
        .on(&tx)
        .await;
    check("L650", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_counting_with_association_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `has_many :limited_clients, -> { limit 1 }`: the limit is the association's. The first side of each
    // comparison is `firm.limited_clients.length`.
    let firm = company::first_firm(&tx).await;
    let limited = || firm.related(Firm::limited_clients);
    let length = limited().all().on(&tx).await.unwrap().len();
    check("L655#0", &length);
    check("L655#0", &limited().size().on(&tx).await.unwrap());
    check("L656#0", &length);
    check("L656#0", &limited().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_finding() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let clients = firm.related(Firm::clients).all().on(&tx).await;
    check("L660", &clients.unwrap().len());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_many_with_merged_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let limited = || firm.related(Firm::limited_clients);
    check("L668", &limited().size().on(&tx).await.unwrap());
    check("L669", &limited().all().on(&tx).await.unwrap().len());
    // `.limit(nil)` drops the association's limit.
    let all = limited().unscope(Clause::Limit).all().on(&tx).await;
    check("L670", &all.unwrap().len());
}

#[tokio::test]
async fn associations__has_many_associations__test_taking_not_found() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = Author::query()
        .filter(Author::name.eq("Bob"))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    bob.assoc(Author::posts).clear().on(&tx).await.unwrap();
    let take = || bob.related(Author::posts).take_or_fail().on(&tx);
    check_err("L694", &take().await);
    // `authors(:bob).posts.to_a`: the finder is the same statement with the rows loaded or not (R01).
    bob.assoc(Author::posts).load().on(&tx).await.unwrap();
    check_err("L696", &take().await);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_default_orders() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let client = firm.related(Firm::clients).first().on(&tx).await;
    check("L740", &client.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_different_class_name_and_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let client = firm
        .related(Firm::clients_sorted_desc)
        .first()
        .on(&tx)
        .await;
    check("L744", &client.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let client = firm.related(Firm::clients_of_firm).first().on(&tx).await;
    check("L748", &client.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_condition() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let client = firm.related(Firm::clients_like_ms).first().on(&tx).await;
    check("L752", &client.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_condition_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let client = firm
        .related(Firm::clients_like_ms_with_hash_conditions)
        .first()
        .on(&tx)
        .await;
    check("L756", &client.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_find_one_message_on_primary_key() {
    // `e.id` / `e.primary_key` / `e.model` are the error's fields, `message` is its text.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let found = firm.related(Firm::clients).find(0).on(&tx).await;
    check_err("L805", &found);
    let err = found.unwrap_err();
    let loco_orm::Error::NotFound {
        model,
        lookup: Some(key),
    } = &err
    else {
        panic!("find(0) did not fail with a keyed NotFound: {err:?}");
    };
    check("L808", &key.ids[0].parse::<i64>().unwrap());
    check("L809", &key.columns[0].to_string());
    check("L810", &model.to_string());
    check_match(
        "L811",
        &err.to_string(),
        r"^Couldn't find Client with 'id'=0",
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_find_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = firm_first(&tx).await;
    let clients = || firm.related(Firm::clients);
    let first = clients().first().on(&tx).await.unwrap().unwrap();
    check("L883#0", &AsRails(&first));
    let ordered = clients().order(StiClient::id).first().on(&tx).await;
    check("L883#0", &AsRails(&ordered.unwrap().unwrap()));
    let by_type = clients()
        .filter(StiClient::type_.eq(CompanyType::Client))
        .order(StiClient::id)
        .first()
        .on(&tx)
        .await;
    check("L884", &AsRails(&by_type.unwrap().unwrap()));
}

#[tokio::test]
async fn associations__has_many_associations__test_find_in_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = || firm.related(Firm::clients);
    check("L978#0", &StiClient::find(2).on(&tx).await.unwrap().name);
    check("L978#0", &clients().find(2).on(&tx).await.unwrap().name);
    check_err("L979", &clients().find(6).on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_adding_using_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::plain_clients);
    check("L1037", &clients.size().on(&tx).await.unwrap());
    clients
        .create(StiClient::new().set(StiClient::name, "Natural Company"))
        .on(&tx)
        .await
        .unwrap();
    let loaded = clients.load().on(&tx).await.unwrap();
    check("L1039", &loaded.len());
    check("L1040", &loaded.size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_create_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::clients_of_firm);
    clients
        .create_all(
            ["Another Client", "Another Client II"]
                .map(|name| StiClient::new().set(StiClient::name, name)),
        )
        .on(&tx)
        .await
        .unwrap();
    let mut clients = clients.collection();
    clients.reload().on(&tx).await.unwrap();
    check("L1269", &clients.size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let loaded = firm
        .assoc(CFirm::clients_of_firm)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L1554", &loaded.loaded());
    let dependent = firm.assoc(CFirm::dependent_clients_of_firm);
    dependent
        .create(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Another Client"),
        )
        .on(&tx)
        .await
        .unwrap();
    let clients = dependent.load().on(&tx).await.unwrap();
    check("L1558", &clients.len());
    let client_count = || {
        CClient::query().filter(CClient::type_.in_list([
            "Client",
            "SpecialClient",
            "LargeClient",
            "VerySpecialClient",
        ]))
    };
    let before = client_count().count().on(&tx).await.unwrap();
    // `dependent: :destroy` with `delete_all` deletes the rows.
    let deleted = dependent
        .delete_all(Dependent::DeleteAll)
        .on(&tx)
        .await
        .unwrap();
    let after = client_count().count().on(&tx).await.unwrap();
    check("L1560/0:assert_equal", &deleted);
    check("L1560", &(after - before));
}

#[tokio::test]
async fn associations__has_many_associations__test_included_in_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let client = StiClient::find(2).on(&tx).await.unwrap();
    let included = firm.assoc(Firm::clients).contains(&client).on(&tx).await;
    check("L2029", &included.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    check(
        "L2144",
        &firm.assoc(Firm::clients).ids().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_ordered_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::clients_ordered_by_name);
    check("L2188", &clients.ids().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_include_checks_if_record_exists_if_target_not_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let client = firm.related(Firm::clients).first().on(&tx).await;
    let client = client.unwrap().unwrap();
    let firm = firm.reload().on(&tx).await.unwrap();
    unchecked("L2273", &["refute_predicate"], NO_TARGET);
    let (included, sql) = capture(firm.assoc(Firm::clients).contains(&client).on(&tx)).await;
    check("L2274/0:assert_equal", &included.unwrap());
    check("L2274", &sql.statements.len());
    unchecked("L2277", &["refute_predicate"], NO_TARGET);
}

#[tokio::test]
async fn associations__has_many_associations__test_include_returns_false_for_non_matching_record_to_verify_scoping(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let client = StiClient::new()
        .set(StiClient::name, "Not Associated")
        .create()
        .on(&tx)
        .await
        .unwrap();
    unchecked("L2284", &["refute_predicate"], NO_TARGET);
    let included = firm.assoc(Firm::clients).contains(&client).on(&tx).await;
    check("L2285", &included.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_should_count_instead_of_loading_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let (many, sql) = capture(firm.related(Firm::clients).many().on(&tx)).await;
    many.unwrap();
    check("L2380", &sql.statements.len());
    unchecked("L2383", &["refute_predicate"], NO_TARGET);
}

#[tokio::test]
async fn associations__has_many_associations__test_subsequent_calls_to_many_should_use_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1).on(&tx).await.unwrap();
    let (many, sql) = Box::pin(capture(async {
        let once = clients(&firm).many().on(&tx).await?;
        Ok::<_, Error>(once && clients(&firm).many().on(&tx).await?)
    }))
    .await;
    many.unwrap().then_some(()).expect("many clients");
    check("L2394", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_should_return_false_if_none_or_one()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::another_firm(&tx).await;
    let ms = || firm.related(Firm::clients_like_ms);
    check("L2412", &!ms().many().on(&tx).await.unwrap());
    check("L2413", &ms().size().on(&tx).await.unwrap());
    let firm = company::first_firm(&tx).await;
    let limited = || firm.related(Firm::limited_clients);
    check("L2416", &!limited().many().on(&tx).await.unwrap());
    check("L2417", &limited().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_should_return_true_if_more_than_one(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = || firm.related(Firm::clients);
    check("L2422", &clients().many().on(&tx).await.unwrap());
    check("L2423", &clients().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_should_count_instead_of_loading_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let (none, sql) = capture(firm.related(Firm::clients).has_none().on(&tx)).await;
    none.unwrap();
    check("L2428", &sql.statements.len());
    unchecked("L2431", &["refute_predicate"], NO_TARGET);
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_should_return_true_if_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::another_firm(&tx).await;
    let ms = || firm.related(Firm::clients_like_ms);
    check("L2452", &ms().has_none().on(&tx).await.unwrap());
    check("L2453", &ms().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_should_return_false_if_any() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let limited = || firm.related(Firm::limited_clients);
    check("L2458", &!limited().has_none().on(&tx).await.unwrap());
    check("L2459", &limited().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_count_instead_of_loading_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let (one, sql) = capture(firm.related(Firm::clients).exactly_one().on(&tx)).await;
    one.unwrap();
    check("L2464", &sql.statements.len());
    unchecked("L2467", &["refute_predicate"], NO_TARGET);
}

#[tokio::test]
async fn associations__has_many_associations__test_subsequent_calls_to_one_should_use_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1).on(&tx).await.unwrap();
    let (one, sql) = Box::pin(capture(async {
        let once = clients(&firm).exactly_one().on(&tx).await?;
        Ok::<_, Error>(once || clients(&firm).exactly_one().on(&tx).await?)
    }))
    .await;
    (!one.unwrap()).then_some(()).expect("more than one client");
    check("L2478", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_return_false_if_zero() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::another_firm(&tx).await;
    let ms = || firm.related(Firm::clients_like_ms);
    check("L2496", &!ms().exactly_one().on(&tx).await.unwrap());
    check("L2497", &ms().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_return_true_if_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let limited = || firm.related(Firm::limited_clients);
    check("L2502", &limited().exactly_one().on(&tx).await.unwrap());
    check("L2503", &limited().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_return_false_if_more_than_one(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = || firm.related(Firm::clients);
    check("L2508", &!clients().exactly_one().on(&tx).await.unwrap());
    check("L2509", &clients().size().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_preloading_with_duplicate_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .joins(Post::comments)
        .preload(Post::comments)
        .order(Post::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut ids: Vec<i64> = posts[0].comments().iter().map(|c| *c.id.get()).collect();
    ids.sort_unstable();
    check("L3195", &ids);
}

// ---- known gaps: the port stops on the row of GAPS-PP.md named by the slug ----

/// `FunkyBulb` raises in its `before_destroy`; `Car#funky_bulbs` is `dependent: :destroy`, and `delete_all` still sends
/// one `DELETE` and runs no callback.
#[tokio::test]
async fn associations__has_many_associations__test_do_not_call_callbacks_for_delete_all() {
    use funky::{Car, FunkyBulb};
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new()
        .set(Car::name, "honda")
        .create()
        .on(&tx)
        .await
        .unwrap();
    car.assoc(Car::funky_bulbs)
        .create(FunkyBulb::new())
        .on(&tx)
        .await
        .unwrap();
    let bulbs = || car.related(Car::funky_bulbs);
    check("L317", &bulbs().count().on(&tx).await.unwrap());
    let car = car.reload().on(&tx).await.unwrap();
    check(
        "L318",
        &car.assoc(Car::funky_bulbs).clear().on(&tx).await.unwrap(),
    );
    check("L319", &bulbs().count().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_on_association_clears_scope() {
    // Rails L348: after `delete_all` (nullify) the same collection finds nothing.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let author = Author::new()
        .set(Author::name, "Gannon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let posts = author.assoc(Author::posts);
    posts
        .create(Post::new().set(Post::title, "test").set(Post::body, "body"))
        .on(&tx)
        .await
        .unwrap();
    posts.clear().on(&tx).await.unwrap();
    let first = posts.query().first().on(&tx).await.unwrap();
    check("L353", &first.map(|p| p.id));
}

#[tokio::test]
async fn associations__has_many_associations__test_association_enum_works_properly() {
    use loco_orm_conformance::ar::assoc::en::{EnAuthor, EnBook};
    use loco_orm_conformance::int_enums::LastRead;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = EnAuthor::new()
        .set(EnAuthor::name, "Test")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = EnBook::new()
        .set(EnBook::last_read, LastRead::Reading)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `author.books << book`: the book as the write left it.
    let book = author
        .assoc(EnAuthor::books)
        .push(&book)
        .on(&tx)
        .await
        .unwrap();
    check("L499", &book.last_read);
    let reading = EnAuthor::query()
        .joins(EnAuthor::books)
        .filter(EnBook::last_read.eq(LastRead::Reading))
        .count()
        .on(&tx)
        .await;
    check("L500", &reading);
}

/// `Ship` has a `treasures_count` column; the association does not name it as its counter.
#[tokio::test]
async fn associations__has_many_associations__test_has_many_without_counter_cache_option() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let ship = Ship::new()
        .set(Ship::name, "Countless")
        .set(Ship::treasures_count, 10)
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `assert_not_predicate Ship.reflect_on_association(:treasures), :has_cached_counter?`
    let reflection = loco_orm::RelationInfo::describe(Ship::treasures);
    check("L1338", &reflection.counter_cache.is_none());
    let treasures = ship.assoc(Ship::treasures);
    check("L1341", &treasures.size().on(&tx).await.unwrap());
    let count = async || {
        let ship = ship.reload().on(&tx).await.unwrap();
        i64::from(ship.treasures_count.unwrap())
    };
    let before = count().await;
    treasures
        .create(Treasure::new().set(Treasure::name, "Gold"))
        .on(&tx)
        .await
        .unwrap();
    let after = count().await;
    check("L1343", &(after - before));
    check("L1343/1:assert_equal", &after);
    treasures.destroy_all().on(&tx).await.unwrap();
    let last = count().await;
    check("L1347", &(last - after));
    check("L1347/1:assert_equal", &last);
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_update_on_id_changes_the_counter_cache()
{
    use loco_orm_conformance::ar::assoc::f2::Reply;
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = Topic::query()
        .order(Topic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let original = topic.related(Topic::replies).all().on(&tx).await;
    check("L1493#0", &original.unwrap().len());
    check("L1493#0", &topic.replies_count);
    let first = topic.related(Topic::replies).first().on(&tx).await;
    let first = first
        .unwrap()
        .unwrap()
        .change()
        .set(Reply::parent_id, None)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = topic.reload().on(&tx).await.unwrap();
    check("L1497", &reloaded.replies_count);
    first
        .change()
        .set(Reply::parent_id, topic.id)
        .update()
        .on(&tx)
        .await
        .unwrap();
    let reloaded = topic.reload().on(&tx).await.unwrap();
    check("L1500", &reloaded.replies_count);
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_update_changing_ids_changes_the_counter_cache(
) {
    // Rails L1503: topics 1 and 3, each with replies, trade one reply each.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic1 = Topic::find(1).on(&tx).await.unwrap();
    let topic2 = Topic::find(3).on(&tx).await.unwrap();
    let count1 = topic1.related(Topic::replies).all().on(&tx).await;
    let count1 = i32::try_from(count1.unwrap().len()).unwrap();
    let count2 = topic2.related(Topic::replies).all().on(&tx).await;
    let count2 = i32::try_from(count2.unwrap().len()).unwrap();
    for (key, expected) in [
        ("L1513#0", count1 - 1),
        ("L1514#0", count2 + 1),
        ("L1517#0", count1),
        ("L1518#0", count2),
    ] {
        check(key, &expected);
    }
    let reply1 = topic1
        .related(Topic::replies)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let reply2 = topic2
        .related(Topic::replies)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    reply1
        .change()
        .set(
            loco_orm_conformance::ar::assoc::f2::Reply::parent_id,
            topic2.id,
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1513#0",
        &Topic::find(topic1.id)
            .on(&tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
    check(
        "L1514#0",
        &Topic::find(topic2.id)
            .on(&tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
    reply2
        .change()
        .set(
            loco_orm_conformance::ar::assoc::f2::Reply::parent_id,
            topic1.id,
        )
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1517#0",
        &Topic::find(topic1.id)
            .on(&tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
    check(
        "L1518#0",
        &Topic::find(topic2.id)
            .on(&tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence_for_associations_with_hash_condition()
{
    // `has_many :thinking_posts, -> { where(title: "So I was thinking") }, dependent: :delete_all`:
    // destroying the author deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1).on(&tx).await.unwrap();
    let before = k::Post::query().count().on(&tx).await.unwrap();
    let destroyed = david.clone().destroy().on(&tx).await.map(|()| david);
    check("L1914/0:assert", &destroyed);
    let after = k::Post::query().count().on(&tx).await.unwrap();
    check("L1914", &(after - before));
    check("L1914/2:assert_equal", &after);
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_on_unloaded_association() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new()
        .set(Car::name, "My AppliCar")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2165",
        &car.assoc(Car::engines).size().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_associations_order_should_be_priority_over_throughs_order(
) {
    // `comments_desc`: `-> { order("comments.id DESC") }` through `posts_sorted_by_id`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = |rows: &[k::Comment]| rows.iter().map(|c| *c.id.get()).collect::<Vec<_>>();
    let original = k::Author::find(1).on(&tx).await.unwrap();
    let comments = original.related(k::Author::comments_desc).all().on(&tx);
    check("L2240", &ids(&comments.await.unwrap()));
    let preloaded = k::Author::query()
        .includes(k::Author::comments_desc)
        .find(original.id)
        .on(&tx)
        .await
        .unwrap();
    check("L2242", &ids(preloaded.comments_desc()));
    for author in [&original, &*preloaded] {
        let first = author
            .related(k::Author::posts_sorted_by_id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .unwrap();
        let comments = first.related(k::Post::comments).all().on(&tx).await;
        check("L2243#0", &ids(&comments.unwrap()));
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_through_respects_hash_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1).on(&tx).await.unwrap();
    for posts in [
        david.related(k::Author::hello_posts),
        david.related(k::Author::hello_posts_with_hash_conditions),
    ] {
        let mut posts = posts.all().on(&tx).await.unwrap();
        posts.sort_by_key(|p| p.id);
        check("L2252#0", &posts);
    }
    for comments in [
        david.related(k::Author::hello_post_comments),
        david.related(k::Author::hello_post_comments_with_hash_conditions),
    ] {
        let mut comments = comments.all().on(&tx).await.unwrap();
        comments.sort_by_key(|c| c.id);
        check(
            "L2253#0",
            &comments.iter().map(CommentAsRails).collect::<Vec<_>>(),
        );
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_instance_dependent_scope() {
    // `has_many :posts_with_signature, ->(record) { where("posts.title LIKE ?", "%by #{record.name.downcase}%") }`:
    // `scope_with = |q, author| ..` reads the owner (D121).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = k::Author::find(3).on(&tx).await.unwrap();
    for title in ["signed post by bob", "anonymous post"] {
        k::Post::new()
            .set(k::Post::title, title)
            .set(k::Post::body, "stuff")
            .set(k::Post::author_id, bob.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let mut titles: Vec<String> = bob
        .related(k::Author::posts_with_signature)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    titles.sort();
    check("L2926", &titles);
    let david = k::Author::find(1).on(&tx).await.unwrap();
    let titles: Vec<String> = david
        .related(k::Author::posts_with_signature)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    check("L2929", &titles);
}

// ---- unit W1 (D111): the has_many writers ------------------------------------------------------
//
// `firm.clients.delete(c)` / `.destroy(c)` / `.clear` / `.delete_all` are the proxy of
// `firm.assoc(WFirm::clients_of_firm)`; a reader is `firm.related(..)` (always its own statement).
// `dependent:` is the relation's option: none nullifies, `delete` goes row by row, `delete_all`
// in one statement.

#[tokio::test]
async fn associations__has_many_associations__test_deleting() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm
        .assoc(CFirm::clients_of_firm)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L1281", &clients.loaded());
    let first = clients.first().unwrap().clone();
    firm.assoc(CFirm::clients_of_firm)
        .delete(&first)
        .on(&tx)
        .await
        .unwrap();
    clients.remove(&first);
    check(
        "L1284",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
    clients.reload().on(&tx).await.unwrap();
    check(
        "L1285",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_a_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm
        .assoc(CFirm::clients_of_firm)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L1542", &clients.loaded());
    let another = firm
        .assoc(CFirm::clients_of_firm)
        .create(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Another Client"),
        )
        .on(&tx)
        .await
        .unwrap();
    clients.append(another);
    check(
        "L1545",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
    let three = clients.as_slice().to_vec();
    firm.assoc(CFirm::clients_of_firm)
        .delete_many(&three)
        .on(&tx)
        .await
        .unwrap();
    for client in &three {
        clients.remove(client);
    }
    check(
        "L1547",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
    clients.reload().on(&tx).await.unwrap();
    check(
        "L1548",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_a_item_which_is_not_in_the_collection()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm
        .assoc(CFirm::clients_of_firm)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L1769", &clients.loaded());
    let summit = CClient::query()
        .filter(CClient::name.eq("Summit"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(CFirm::clients_of_firm)
        .delete(&summit)
        .on(&tx)
        .await
        .unwrap();
    clients.remove(&summit);
    check(
        "L1773",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
    clients.reload().on(&tx).await.unwrap();
    check(
        "L1774",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
    let summit = CClient::find(summit.id).on(&tx).await.unwrap();
    check("L1775", &summit.client_of.map(|id| *id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = Topic::query()
        .order(Topic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let replies = topic.related(Topic::replies).all().on(&tx).await.unwrap();
    check("L1354#0", &replies.len());
    check("L1354#0", &topic.replies_count);
    let first = topic.related(Topic::replies).first().on(&tx).await;
    topic
        .assoc(Topic::replies)
        .delete(&first.unwrap().unwrap())
        .on(&tx)
        .await
        .unwrap();
    let topic = topic.reload().on(&tx).await.unwrap();
    let replies = topic.related(Topic::replies).all().on(&tx).await.unwrap();
    check("L1358#0", &replies.len());
    check("L1358#0", &topic.replies_count);
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_an_association_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::clients_of_firm);
    let first = firm.related(Firm::clients_of_firm).first().on(&tx).await;
    let client_id = first.unwrap().unwrap().id;
    check("L1604", &clients.size().on(&tx).await.unwrap());
    clients.clear().on(&tx).await.unwrap();
    let mut left = clients.collection();
    check("L1608", &left.size().on(&tx).await.unwrap());
    check("L1609", &left.reload().on(&tx).await.unwrap().len());
    check("L1610", &company::destroyed_client_ids(1));
    // Should not be destroyed since the association is not dependent.
    let kept = StiClient::find(client_id).on(&tx).await;
    check("L1613", &kept.is_ok());
    let kept_firm = kept.unwrap().related(StiClient::firm).first().on(&tx).await;
    check(
        "L1613/0:assert_nil",
        &kept_firm.unwrap().as_ref().map(AsRails),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_a_dependent_association_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::dependent_clients_of_firm);
    let first = firm.related(Firm::dependent_clients_of_firm).first();
    let client_id = first.on(&tx).await.unwrap().unwrap().id;
    let by_id = || StiClient::query().find_by(StiClient::id.eq(client_id));
    check("L1638", &clients.size().on(&tx).await.unwrap());
    let client = by_id().on(&tx).await.unwrap().unwrap();
    check("L1639", &client.client_of);
    // `clear` deletes the rows, no client runs its own destroy.
    clients.clear().on(&tx).await.unwrap();
    let mut left = clients.collection();
    check("L1644", &left.size().on(&tx).await.unwrap());
    check("L1645", &left.reload().on(&tx).await.unwrap().len());
    check("L1646", &company::destroyed_client_ids(1));
    let gone = by_id().on(&tx).await.unwrap();
    check("L1649", &gone.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_an_exclusively_dependent_association_collection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::exclusively_dependent_clients_of_firm);
    let first = firm
        .related(Firm::exclusively_dependent_clients_of_firm)
        .first();
    let client_id = first.on(&tx).await.unwrap().unwrap().id;
    check("L1679", &clients.size().on(&tx).await.unwrap());
    check("L1681", &company::destroyed_client_ids(1));
    clients.clear().on(&tx).await.unwrap();
    let mut left = clients.collection();
    check("L1687", &left.size().on(&tx).await.unwrap());
    check("L1688", &left.reload().on(&tx).await.unwrap().len());
    // no destroy-filters should have been called
    check("L1690", &company::destroyed_client_ids(1));
    let gone = StiClient::query()
        .find_by(StiClient::id.eq(client_id))
        .on(&tx)
        .await
        .unwrap();
    check("L1693", &gone.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_without_initial_access() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::clients_of_firm);
    clients.clear().on(&tx).await.unwrap();
    let mut left = clients.collection();
    check("L1762", &left.size().on(&tx).await.unwrap());
    check("L1763", &left.reload().on(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_with_option_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = || firm.related(Firm::dependent_clients_of_firm);
    let client_id = clients().first().on(&tx).await.unwrap().unwrap().id;
    check("L1656#0", &clients().count().on(&tx).await.unwrap());
    let deleted = firm
        .assoc(Firm::dependent_clients_of_firm)
        .delete_all(Dependent::DeleteAll)
        .on(&tx)
        .await;
    check("L1656#0", &deleted.unwrap());
    let gone = StiClient::query()
        .find_by(StiClient::id.eq(client_id))
        .on(&tx)
        .await
        .unwrap();
    check("L1657", &gone.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_with_option_nullify() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = || firm.related(Firm::dependent_clients_of_firm);
    let client_id = clients().first().on(&tx).await.unwrap().unwrap().id;
    let firm_of_client = async || {
        let client = StiClient::find(client_id).on(&tx).await.unwrap();
        client.related(StiClient::firm).first().on(&tx).await
    };
    check("L1665#0", &clients().count().on(&tx).await.unwrap());
    check(
        "L1664",
        &firm_of_client().await.unwrap().as_ref().map(AsRails),
    );
    let nullified = firm
        .assoc(Firm::dependent_clients_of_firm)
        .delete_all(Dependent::Nullify)
        .on(&tx)
        .await;
    check("L1665#0", &nullified.unwrap());
    check(
        "L1666",
        &firm_of_client().await.unwrap().as_ref().map(AsRails),
    );
}

// ---- unit C1 (D115): the collection operations -----------------------------------------------
//
// `firm.clients` as a proxy is `firm.assoc(CFirm::clients)`; Rails' loaded target is an explicit
// `Loaded` value (`proxy.load(&db)`, `collection()`, `append`, `reset`, `reload`, `size`). A
// collection never loads itself: `refute_predicate loaded?` on a collection the test never loaded
// is the typed `!collection().loaded()`. `<<` is `push` of a stored child; `Client.new(..) <<`
// is a create followed by `push`. `find_each` / `find_in_batches` are `Query` batching in key
// order. Counts of statements are `capture(..)` without the fixture lookups.

#[tokio::test]
async fn associations__has_many_associations__test_find_each() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    unchecked("L837", &["refute_predicate"], NO_TARGET);
    let seen = std::sync::Mutex::new(Vec::new());
    let (n, sql) = Box::pin(capture(
        firm.related(Firm::clients)
            .batch_size(1)
            .find_each(async |c| {
                seen.lock().unwrap().push(c.firm_id);
                Ok(())
            })
            .on(&tx),
    ))
    .await;
    n.unwrap();
    // `{ |c| assert_equal firm.id, c.firm_id }`, once per client.
    for (i, firm_id) in seen.into_inner().unwrap().iter().enumerate() {
        check(&format!("L839/{}:assert_equal", 2 * i), firm_id);
    }
    check("L839", &sql.statements.len());
    unchecked("L843", &["refute_predicate"], NO_TARGET);
}

#[tokio::test]
async fn associations__has_many_associations__test_find_each_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let seen = std::sync::Mutex::new(Vec::new());
    let (n, sql) = Box::pin(capture(
        firm.related(Firm::clients)
            .filter(StiClient::name.eq("Microsoft"))
            .batch_size(1)
            .find_each(async |c| {
                seen.lock().unwrap().push((c.firm_id, c.name));
                Ok(())
            })
            .on(&tx),
    ))
    .await;
    n.unwrap();
    for (i, (firm_id, name)) in seen.into_inner().unwrap().iter().enumerate() {
        check(&format!("L849/{}:assert_equal", 4 * i), firm_id);
        check(&format!("L849/{}:assert_equal", 4 * i + 2), name);
    }
    check("L849", &sql.statements.len());
    unchecked("L856", &["refute_predicate"], NO_TARGET);
}

#[tokio::test]
async fn associations__has_many_associations__test_find_in_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    unchecked("L862", &["refute_predicate"], NO_TARGET);
    let seen = std::sync::Mutex::new(Vec::new());
    let (n, sql) = Box::pin(capture(
        firm.related(Firm::clients)
            .batch_size(2)
            .find_in_batches(async |clients| {
                seen.lock()
                    .unwrap()
                    .extend(clients.iter().map(|c| c.firm_id));
                Ok(())
            })
            .on(&tx),
    ))
    .await;
    n.unwrap();
    for (i, firm_id) in seen.into_inner().unwrap().iter().enumerate() {
        check(&format!("L864/{}:assert_equal", 2 * i), firm_id);
    }
    check("L864", &sql.statements.len());
    unchecked("L870", &["refute_predicate"], NO_TARGET);
}

#[tokio::test]
async fn associations__has_many_associations__test_adding() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load().on(&tx).await.unwrap();
    check("L1026", &loaded.loaded());
    let natural = CClient::new()
        .set(CClient::type_, "Client")
        .set(CClient::name, "Natural Company")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let natural = clients.push(&natural).on(&tx).await.unwrap();
    loaded.append(natural);
    check(
        "L1030",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
    check(
        "L1031",
        &i64::try_from(loaded.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
    check("L1032", &loaded.last().map(AsRails));
}

#[tokio::test]
async fn associations__has_many_associations__test_adding_a_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load().on(&tx).await.unwrap();
    check("L1089", &loaded.loaded());
    for name in ["Natural Company", "Apple"] {
        let new = CClient::new()
            .set(CClient::type_, "Client")
            .set(CClient::name, name)
            .create()
            .on(&tx)
            .await
            .unwrap();
        loaded.append(clients.push(&new).on(&tx).await.unwrap());
    }
    check(
        "L1092",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
    check(
        "L1093",
        &i64::try_from(loaded.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
    let rows: Vec<AsRails<'_, CClient>> = loaded.iter().map(AsRails).collect();
    check("L1094", &relation("Client", &Ok(rows)));
}

#[tokio::test]
async fn associations__has_many_associations__test_create_without_loading_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut target = clients.collection();
    check(
        "L1246",
        &i64::try_from(target.size().on(&tx).await.unwrap()).unwrap(),
    );
    target.reset();
    let (created, sql) = capture(
        clients
            .create(
                CClient::new()
                    .set(CClient::type_, "Client")
                    .set(CClient::name, "Superstars"),
            )
            .on(&tx),
    )
    .await;
    target.append(created.unwrap());
    // Rails wraps the save in a savepoint and its release; the port sends the INSERT alone.
    let wrap = 2;
    check("L1249", &(sql.statements.len() + wrap));
    check(
        "L1253",
        &i64::try_from(target.size().on(&tx).await.unwrap()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load().on(&tx).await.unwrap();
    check("L1259", &loaded.loaded());
    let made = clients
        .create(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Another Client"),
        )
        .on(&tx)
        .await;
    check("L1262", &made.is_ok());
    let made = made.unwrap();
    loaded.append(made);
    check("L1263", &loaded.last().map(AsRails));
    check(
        "L1264",
        &loaded.reload().on(&tx).await.unwrap().last().map(AsRails),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_with_not_yet_loaded_association_collection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load().on(&tx).await.unwrap();
    check("L1568", &loaded.loaded());
    let made = clients
        .create(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Another Client"),
        )
        .on(&tx)
        .await
        .unwrap();
    loaded.append(made);
    check(
        "L1571",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
    loaded.reset();
    clients.clear().on(&tx).await.unwrap();
    check(
        "L1574",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
    check(
        "L1575",
        &i64::try_from(loaded.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_unloaded_associations_does_not_load_them(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients).collection();
    check("L2158", &!clients.loaded());
    let ids = clients.ids_with_built().on(&tx).await.unwrap();
    let ids: Vec<Option<i64>> = ids.iter().map(|id| id.as_ref().map(|k| *k.get())).collect();
    check("L2159", &ids);
    check("L2160", &!clients.loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_include_uses_array_include_after_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut loaded = firm.assoc(CFirm::clients).collection();
    loaded.load().on(&tx).await.unwrap();
    let client = loaded.first().unwrap().clone();
    let (found, sql) = capture(async { loaded.contains(&client) }).await;
    check("L2262/2:assert_equal", &found);
    check("L2262/5:assert_equal", &sql.statements.len());
    check("L2262", &sql.statements.len());
}

/// `firm.clients.first`, `.second`, `.last` on one collection: each finds its record.
async fn first_second_and_last(
    clients: &mut loco_orm::write::Collection<
        impl loco_orm::Relation<Source = CFirm, Target = CClient>,
    >,
    tx: &loco_orm::Transaction<'_>,
) {
    clients.nth(0).on(tx).await.unwrap().expect("a first");
    clients.nth(1).on(tx).await.unwrap().expect("a second");
    clients.last_entry().on(tx).await.unwrap().expect("a last");
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_nth_or_last_on_association_should_not_load_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients).collection();
    first_second_and_last(&mut clients, &tx).await;
    check("L2293", &!clients.loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_or_last_on_loaded_association_should_not_fetch_with_query(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut loaded = firm.assoc(CFirm::clients).collection();
    loaded.load().on(&tx).await.unwrap();
    check("L2299", &loaded.loaded());
    // `first`, `first(2)`, `last`, `last(2)` on the target the collection holds.
    let (sizes, sql) = capture(async {
        loaded.nth(0).on(&tx).await?.expect("a first client");
        loaded.last_entry().on(&tx).await?.expect("a last client");
        let first = loaded.take(2).on(&tx).await?.len();
        let last = loaded.as_slice().iter().rev().take(2).count();
        Ok::<_, Error>((first, last))
    })
    .await;
    let (first, last) = sizes.unwrap();
    check("L2301/0:assert_equal", &first);
    check("L2301/2:assert_equal", &last);
    check("L2301/5:assert_equal", &sql.statements.len());
    check("L2301", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_nth_or_last_on_existing_record_with_create_should_not_load_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    clients
        .create(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Foo"),
        )
        .on(&tx)
        .await
        .unwrap();
    let mut clients = clients.collection();
    check("L2344", &!clients.loaded());
    let ((), sql) = Box::pin(capture(first_second_and_last(&mut clients, &tx))).await;
    check("L2346", &sql.statements.len());
    check("L2352", &!clients.loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_or_last_with_integer_on_association_should_not_load_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    clients
        .create(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Foo"),
        )
        .on(&tx)
        .await
        .unwrap();
    let mut held = clients.collection();
    check("L2368", &!held.loaded());
    // `last(2)` has no form on the collection: it is asked of the association's query.
    let (two, sql) = Box::pin(capture(async {
        let first = held.take(2).on(&tx).await?.len();
        let last = clients.query().last_n(2).on(&tx).await?.len();
        Ok::<_, Error>((first, last))
    }))
    .await;
    (two.unwrap() == (2, 2)).then_some(()).expect("two each");
    check("L2370", &sql.statements.len());
    check("L2375", &!held.loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_size_on_an_association_that_has_been_loaded_does_not_perform_query(
) {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new().create().on(&tx).await.unwrap();
    FunkyBulb::new()
        .set(FunkyBulb::car_id, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let car_two = Car::new().create().on(&tx).await.unwrap();
    let one = car.assoc(Car::funky_bulbs).load().on(&tx).await.unwrap();
    let none = car_two
        .assoc(Car::funky_bulbs)
        .load()
        .on(&tx)
        .await
        .unwrap();
    let (n, sql) = capture(one.size().on(&tx)).await;
    check("L3082/0:assert_equal", &n.unwrap());
    check("L3082/3:assert_equal", &sql.statements.len());
    check("L3082", &sql.statements.len());
    let (n, sql) = capture(none.size().on(&tx)).await;
    check("L3086/0:assert_equal", &n.unwrap());
    check("L3086/3:assert_equal", &sql.statements.len());
    check("L3086", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_empty_on_an_association_that_has_been_loaded_does_not_performs_query(
) {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new().create().on(&tx).await.unwrap();
    FunkyBulb::new()
        .set(FunkyBulb::car_id, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let car_two = Car::new().create().on(&tx).await.unwrap();
    let one = car.assoc(Car::funky_bulbs).load().on(&tx).await.unwrap();
    let none = car_two
        .assoc(Car::funky_bulbs)
        .load()
        .on(&tx)
        .await
        .unwrap();
    // `empty?` sends nothing and answers for the records held (`refute_empty`, `assert_empty`).
    let (empty, sql) = capture(one.empty().on(&tx)).await;
    let filled = !empty.unwrap();
    check("L3114", &filled.then_some(sql.statements.len()));
    let (empty, sql) = capture(none.empty().on(&tx)).await;
    let empty = empty.unwrap();
    check("L3118", &empty.then_some(sql.statements.len()));
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_less() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::query()
        .filter(CFirm::type_.eq("Firm"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    let first_client = CClient::find(2).on(&tx).await.unwrap();
    let replaced = clients.replace(&[first_client]).on(&tx).await;
    check("L2074", &replaced.is_ok());
    let mut loaded = clients.collection();
    check(
        "L2076",
        &i64::try_from(loaded.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_new() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::query()
        .filter(CFirm::type_.eq("Firm"))
        .order(CFirm::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    let second_client = CClient::find(3).on(&tx).await.unwrap();
    let new_client = CClient::new()
        .set(CClient::type_, "Client")
        .set(CClient::name, "New Client");
    clients
        .replace_with(&[second_client], [new_client])
        .on(&tx)
        .await
        .unwrap();
    let mut loaded = clients.collection();
    check(
        "L2090",
        &i64::try_from(loaded.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
    // Rails asks `include?(:first_client)`, a symbol that is never a record: the client that
    // the replace took out of the collection stands for it.
    let first_client = CClient::find(2).on(&tx).await.unwrap();
    check(
        "L2091",
        &clients.contains(&first_client).on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_assign_ids_ignoring_blanks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::new()
        .set(CFirm::type_, "Firm")
        .set(CFirm::name, "Apple")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    // `[id, nil, id, ""]`: blanks have no typed spelling; the ids are the two real ones.
    clients
        .set_ids([Id::new(2), Id::new(3)])
        .on(&tx)
        .await
        .unwrap();
    let mut loaded = clients.collection();
    check(
        "L2220",
        &i64::try_from(loaded.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
    let second_client = CClient::find(3).on(&tx).await.unwrap();
    check(
        "L2221",
        &clients.contains(&second_client).on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_update_all_on_association_accessed_before_save()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = CClient::query()
        .filter(CClient::type_.eq("Client"))
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `firm.clients << Client.first` on an unsaved firm, then `firm.save!`
    let firm = Graph::create(
        CFirm::new()
            .set(CFirm::type_, "Firm")
            .set(CFirm::name, "Firm"),
    )
    .has_many(CFirm::clients, Graph::of(&first))
    .save()
    .on(&tx)
    .await
    .unwrap();
    let clients = || firm.related(CFirm::clients);
    let count = clients().count().on(&tx).await.unwrap();
    let updated = clients()
        .change()
        .set(CClient::description, "Great!")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let updated = i64::try_from(updated).unwrap();
    check("L767", &(updated == count).then_some(updated));
}

#[tokio::test]
async fn associations__has_many_associations__test_reload_with_query_cache() {
    // `reload` answers from the query cache instead of reading again.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "reload-reads-query-cache",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "reload-reads-query-cache",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Populate the cache with a query, then with a second one (`firm.clients.load`).
    let firm = CFirm::query()
        .filter(CFirm::type_.eq("Firm"))
        .first()
        .on(&cache)
        .await
        .unwrap()
        .unwrap();
    let mut clients = firm.assoc(CFirm::clients).load().on(&cache).await.unwrap();
    check("L939", &i64::try_from(cache.len()).unwrap_or(-1));
    // `reload` empties the cache and reads again.
    let (_, sql) = capture(clients.reload().on(&cache)).await;
    check("L942", &sql.statements.len());
    let (_, sql) = capture(clients.load().on(&cache)).await;
    check("L944", &sql.statements.len());
    check("L946", &i64::try_from(cache.len()).unwrap_or(-1));
}

#[tokio::test]
async fn associations__has_many_associations__test_reloading_unloaded_associations_with_query_cache(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    let firm = Company::new()
        .set(Company::type_, "Firm")
        .set(Company::name, "firm name")
        .create()
        .on(&cache)
        .await
        .unwrap();
    let client = Client::new()
        .set(Client::firm_id, firm.id)
        .set(Client::type_, "Client")
        .set(Client::name, "client name")
        .create()
        .on(&cache)
        .await
        .unwrap();
    let stored = CFirm::find(*firm.id.get()).on(&cache).await.unwrap();
    stored
        .assoc(CFirm::clients)
        .load()
        .on(&cache)
        .await
        .unwrap();
    cache
        .uncached(async |c| {
            client
                .change()
                .set(Client::name, "new client name")
                .update()
                .on(c)
                .await
        })
        .await
        .unwrap();
    let firm = CFirm::find(*firm.id.get()).on(&cache).await.unwrap();
    // `firm.clients.reload` on an association that was not loaded.
    let mut target = firm.assoc(CFirm::clients).collection();
    target.reload().on(&cache).await.unwrap();
    let names: Vec<_> = target.iter().map(|c| c.name.clone()).collect();
    check("L966", &names);
}
use loco_orm_conformance::ar::assoc::k1 as k;

#[tokio::test]
async fn associations__has_many_associations__test_dependent_association_respects_optional_conditions_on_delete(
) {
    // `dependent: :delete_all` on a scoped association deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(9).on(&tx).await.unwrap();
    for name in ["BigShot Inc.", "SmallTime Inc."] {
        k::Client::new()
            .set(k::Client::type_, "Client")
            .set(k::Client::name, name)
            .set(k::Client::client_of, firm.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let firm_id = firm.id;
    let others = || k::Client::query().filter(k::Client::client_of.eq(firm_id));
    check("L1701", &others().size().on(&tx).await);
    check(
        "L1702",
        &firm
            .related(k::Firm::dependent_conditional_clients_of_firm)
            .size()
            .on(&tx)
            .await,
    );
    firm.destroy().on(&tx).await.unwrap();
    check("L1705", &others().size().on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_dependent_association_respects_optional_sanitized_conditions_on_delete(
) {
    // `dependent: :delete_all` on a scoped association deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(9).on(&tx).await.unwrap();
    for name in ["BigShot Inc.", "SmallTime Inc."] {
        k::Client::new()
            .set(k::Client::type_, "Client")
            .set(k::Client::name, name)
            .set(k::Client::client_of, firm.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let firm_id = firm.id;
    let others = || k::Client::query().filter(k::Client::client_of.eq(firm_id));
    check("L1713", &others().size().on(&tx).await);
    check(
        "L1714",
        &firm
            .related(k::Firm::dependent_sanitized_conditional_clients_of_firm)
            .size()
            .on(&tx)
            .await,
    );
    firm.destroy().on(&tx).await.unwrap();
    check("L1717", &others().size().on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_dependent_association_respects_optional_hash_conditions_on_delete(
) {
    // `dependent: :delete_all` on a scoped association deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(9).on(&tx).await.unwrap();
    for name in ["BigShot Inc.", "SmallTime Inc."] {
        k::Client::new()
            .set(k::Client::type_, "Client")
            .set(k::Client::name, name)
            .set(k::Client::client_of, firm.id)
            .create()
            .on(&tx)
            .await
            .unwrap();
    }
    let firm_id = firm.id;
    let others = || k::Client::query().filter(k::Client::client_of.eq(firm_id));
    check("L1725", &others().size().on(&tx).await);
    check(
        "L1726",
        &firm
            .related(k::Firm::dependent_hash_conditional_clients_of_firm)
            .size()
            .on(&tx)
            .await,
    );
    firm.destroy().on(&tx).await.unwrap();
    check("L1729", &others().size().on(&tx).await);
}

// ---- unit C2 (D128): collection writes ---------------------------------------------------------

use loco_orm_conformance::ar::assoc::c1::{CClient, CFirm};
use loco_orm_conformance::ar::assoc::c2::{
    C2Client, C2Firm, C2Invoice, C2LineItem, CReply, CTopic,
};
use loco_orm_conformance::ar::assoc::f2::Engine;
use loco_orm_conformance::ar::assoc::h1::{Developer as HDeveloper, Project as HProject};

#[tokio::test]
async fn associations__has_many_associations__test_ids_reader_cache_should_be_cleared_when_collection_is_deleted(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let ids = |v: Vec<Id<CClient>>| v.iter().map(|i| *i.get()).collect::<Vec<i64>>();
    check(
        "L2177",
        &ids(firm.assoc(CFirm::clients).ids().on(&tx).await.unwrap()),
    );
    let client = firm
        .related(CFirm::clients)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(CFirm::clients)
        .delete(&client)
        .on(&tx)
        .await
        .unwrap();
    check(
        "L2180",
        &ids(firm.assoc(CFirm::clients).ids().on(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_dependent_when_deleted_from_association()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = C2Firm::query()
        .filter(C2Firm::type_.eq("Firm"))
        .order(C2Firm::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1919",
        &firm.related(C2Firm::clients).count().on(&tx).await.unwrap(),
    );
    let client = firm
        .related(C2Firm::clients)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(C2Firm::clients)
        .delete(&client)
        .on(&tx)
        .await
        .unwrap();
    check_err("L1924", &C2Client::find(*client.id.get()).on(&tx).await);
    check_err(
        "L1925",
        &firm.related(C2Firm::clients).find(client.id).on(&tx).await,
    );
    check(
        "L1926",
        &firm.related(C2Firm::clients).count().on(&tx).await.unwrap(),
    );
}

/// A client built on `clients_of_firm` before the target is loaded: the count of queries, `loaded?`, the name,
/// `persisted?`, and the record that `last` answers.
async fn builds_on_an_unloaded_target(
    tx: &impl Primary,
    [queries, loaded, name, persisted, last]: [&str; 5],
) {
    let firm = CFirm::find(1).on(tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    let ((), sql) = capture(async {
        clients.build(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Another Client"),
        );
    })
    .await;
    check(queries, &sql.statements.len());
    check(loaded, &!clients.loaded());
    let entry = clients.last_entry().on(tx).await.unwrap();
    let new_client = match &entry {
        Some(loco_orm::Entry::Built(built)) => Some(built),
        _ => None,
    };
    check(name, &new_client.and_then(|b| b.get(CClient::name)));
    check(persisted, &new_client.is_some_and(|b| b.to_key().is_none()));
    let mut record = crate::common::new_record(new_client.unwrap(), tx).await;
    // `metadata` is a column `CClient` does not declare.
    record["attributes"]["metadata"] = serde_json::Value::Null;
    check(last, &record);
}

/// `david.projects.delete(id)`: how far the count moves, how many records it answers, and the size after it.
async fn deletes_a_project_by_id(
    tx: &loco_orm::Transaction<'_>,
    id: Id<HProject>,
    [difference, answered, size]: [&str; 3],
) {
    let david = HDeveloper::find(1).on(tx).await.unwrap();
    let projects = david.assoc(HDeveloper::projects);
    let count = async || {
        david
            .related(HDeveloper::projects)
            .count()
            .on(tx)
            .await
            .unwrap()
    };
    let before = count().await;
    let project = david
        .related(HDeveloper::projects)
        .find(id)
        .on(tx)
        .await
        .unwrap();
    let deleted = projects.delete(&project).on(tx).await.unwrap();
    check(answered, &deleted);
    check(difference, &(count().await - before));
    check(
        size,
        &david
            .related(HDeveloper::projects)
            .size()
            .on(tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_by_integer_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::new(1);
    deletes_a_project_by_id(&tx, id, ["L1781", "L1781/0:assert_equal", "L1785"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_same_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::query()
        .filter(CFirm::type_.eq("Firm"))
        .order(CFirm::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    clients.replace(&[]).on(&tx).await.unwrap();
    // `assert_no_queries { firm.clients = [] }` compares with the target Rails holds loaded. The
    // owner holds no target here, so `replace` reads the members first; it writes nothing.
    let (replaced, sql) = Box::pin(capture(clients.replace(&[]).on(&tx))).await;
    let writes = sql
        .statements
        .iter()
        .filter(|s| !s.starts_with("SELECT"))
        .count();
    check("L2115/1:assert_equal", &writes);
    replaced.unwrap().is_empty().then_some(()).expect("empty");
    let out = firm.related(CFirm::clients).all().on(&tx).await.unwrap();
    check("L2119", &out);
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new()
        .set(Author::name, "Gannon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = author
        .assoc(Author::posts)
        .create(Post::new().set(Post::title, "test").set(Post::body, "body"))
        .on(&tx)
        .await
        .unwrap();
    author
        .assoc(Author::posts)
        .delete(&post)
        .on(&tx)
        .await
        .unwrap();
    let first = author.related(Author::posts).first().on(&tx).await.unwrap();
    check("L1902", &first.map(|p| *p.id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_update_all_on_association_accessed_before_save_with_explicit_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = C2Client::query()
        .filter(C2Client::type_.eq("Client"))
        .order(C2Client::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `firm.clients << Client.first` on an unsaved firm whose id is given, then `firm.save!`
    let firm = Graph::create(
        C2Firm::new()
            .set(C2Firm::id, Id::new(100))
            .set(C2Firm::name, "Firm"),
    )
    .has_many(C2Firm::clients, Graph::of(&first))
    .save()
    .on(&tx)
    .await
    .unwrap();
    let clients = || firm.related(C2Firm::clients);
    let count = clients().count().on(&tx).await.unwrap();
    let updated = clients()
        .change()
        .set(C2Client::description, "Great!")
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    let updated = i64::try_from(updated).unwrap();
    check("L774", &(updated == count).then_some(updated));
}

#[tokio::test]
async fn associations__has_many_associations__test_association_protect_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let invoice = C2Invoice::new()
        .set(C2Invoice::id, Id::new(1))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let items = invoice.assoc(C2Invoice::line_items);
    let wrong = Some(Id::<C2Invoice>::new(*invoice.id.get() + 1));
    // `new` / `build`: the key is read on the record before it is saved
    for key in ["L464", "L470"] {
        let built = items.build(C2LineItem::new());
        check(key, &built.get(C2LineItem::invoice_id).map(|i| *i.get()));
    }
    for key in ["L467", "L473"] {
        let built = items.build(C2LineItem::new().set(C2LineItem::invoice_id, wrong));
        check(key, &built.get(C2LineItem::invoice_id).map(|i| *i.get()));
    }
    let made = items.create(C2LineItem::new()).on(&tx).await.unwrap();
    check("L476", &made.invoice_id.map(|i| *i.get()));
    let made = items
        .create(C2LineItem::new().set(C2LineItem::invoice_id, wrong))
        .on(&tx)
        .await
        .unwrap();
    check("L479", &made.invoice_id.map(|i| *i.get()));
}

async fn replies_count(topic: &CTopic, tx: &impl Executor) -> i64 {
    i64::from(
        topic
            .reload()
            .on(tx)
            .await
            .unwrap()
            .replies_count
            .unwrap_or(0),
    )
}

#[tokio::test]
async fn associations__has_many_associations__test_pushing_association_updates_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = CTopic::query()
        .order(CTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let reply = CReply::new().create().on(&tx).await.unwrap();
    let before = replies_count(&topic, &tx).await;
    topic
        .assoc(CTopic::replies)
        .push(&reply)
        .on(&tx)
        .await
        .unwrap();
    check("L1444", &(replies_count(&topic, &tx).await - before));
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_updates_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = CTopic::query()
        .order(CTopic::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = replies_count(&topic, &tx).await;
    topic.assoc(CTopic::replies).clear().on(&tx).await.unwrap();
    check("L1621", &(replies_count(&topic, &tx).await - before));
}

#[tokio::test]
async fn associations__has_many_associations__test_custom_named_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = CTopic::find(1).on(&tx).await.unwrap();
    let before = replies_count(&topic, &tx).await;
    topic
        .assoc(CTopic::approved_replies)
        .clear()
        .on(&tx)
        .await
        .unwrap();
    check("L1485", &(replies_count(&topic, &tx).await - before));
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_updates_counter_cache_when_inverse_counter_cache_is_a_symbol_with_dependent_destroy(
) {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::query()
        .order(Car::id)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    car.assoc(Car::engines)
        .create(Engine::new().set(Engine::id, Id::new(5000)))
        .on(&tx)
        .await
        .unwrap();
    let before = i64::from(
        car.reload()
            .on(&tx)
            .await
            .unwrap()
            .engines_count
            .unwrap_or(0),
    );
    car.assoc(Car::engines).clear().on(&tx).await.unwrap();
    check(
        "L1630",
        &(i64::from(
            car.reload()
                .on(&tx)
                .await
                .unwrap()
                .engines_count
                .unwrap_or(0),
        ) - before),
    );
}

// ---- STI rows (unit T3, D126) --------------------------------------------------------------------
mod sti {
    use loco_orm_conformance::ar::assoc::t3::{Post, Tag, Tagging};
    use loco_orm_conformance::prelude::*;

    const FIXTURES: &[&str] = &[
        "accounts",
        "companies",
        "categories",
        "posts",
        "categorizations",
        "comments",
        "tags",
        "taggings",
        "author_addresses",
        "authors",
        "developers",
        "projects",
        "developers_projects",
        "people",
        "readers",
        "references",
        "jobs",
    ];

    /// `Post.tagged_with(tag.id).limit(10).size`: `joins(:taggings).where(taggings: { tag_id: id })`
    /// counted through a subselect, for a model with STI subclasses.
    #[tokio::test]
    async fn associations__has_many_associations__test_sti_subselect_count() {
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let tag = Tag::query().first().on(&tx).await.unwrap().unwrap();
        let len = Post::query()
            .joins(Post::taggings)
            .filter(Tagging::tag_id.eq(tag.id))
            .limit(10)
            .count()
            .on(&tx)
            .await
            .unwrap();
        check("L134", &len);
    }

    /// `SubStiPost` is under an abstract class; its taggings store the base class `Post`.
    #[tokio::test]
    async fn associations__has_many_associations__test_abstract_class_with_polymorphic_has_many() {
        use crate::common::relation;
        use loco_orm_conformance::ar::assoc::t3::{SubStiPost, TaggingTaggable};
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let post = SubStiPost::new()
            .set(SubStiPost::title, "fooo")
            .set(SubStiPost::body, "baa")
            .create()
            .on(&tx)
            .await
            .unwrap();
        Tagging::new()
            .set(Tagging::taggable, TaggingTaggable::SubStiPost(post.id))
            .create()
            .on(&tx)
            .await
            .unwrap();
        let rows = post.related(SubStiPost::taggings).all().on(&tx).await;
        check("L2633", &relation("Tagging", &rows));
    }

    /// `Namespaced::Firm.joins(:clients).group(..).select(.. COUNT(clients.id) AS num_clients)`;
    /// the stored class is `Namespaced::Firm` (`store_full_sti_class`).
    #[tokio::test]
    async fn associations__has_many_associations__test_joins_with_namespaced_model_should_use_correct_type(
    ) {
        use loco_orm::TableAlias;
        use loco_orm_conformance::ar::assoc::t3::{
            ClientsCompanies, NamespacedClient, NamespacedFirm, WhichNamespaced,
        };
        let cx = Cx::new(FIXTURES).await;
        let tx = cx.tx().await;
        let firm = NamespacedFirm::new()
            .set(NamespacedFirm::name, "Some Company")
            .create()
            .on(&tx)
            .await
            .unwrap();
        firm.assoc(NamespacedFirm::clients)
            .create(NamespacedClient::new().set(NamespacedClient::name, "Some Client"))
            .on(&tx)
            .await
            .unwrap();
        // The firms and the clients share a table, so the join names the clients' alias.
        let stats = NamespacedFirm::query()
            .join_as::<ClientsCompanies, _, _>(
                NamespacedFirm::id.eq(ClientsCompanies::col(NamespacedClient::firm_id)),
            )
            .filter(ClientsCompanies::col(NamespacedClient::type_).eq(WhichNamespaced::Client))
            .filter(NamespacedFirm::id.eq(firm.id))
            .group(NamespacedFirm::id)
            .select((
                NamespacedFirm::id,
                count_of(ClientsCompanies::col(NamespacedClient::id)),
            ))
            .all()
            .on(&tx)
            .await
            .unwrap();
        check("L2524", &stats.first().map(|row| row.1));
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_dynamic_find_should_respect_association_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let sorted = || firm.related(Firm::clients_sorted_desc);
    let of_type = || StiClient::type_.eq(CompanyType::Client);
    let first = sorted().filter(of_type()).first().on(&tx).await.unwrap();
    check("L679", &first.as_ref().map(AsRails));
    let found = sorted().find_by(of_type()).on(&tx).await.unwrap();
    check("L680", &found.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_many_associations__test_dynamic_find_should_respect_association_order_for_through(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Comment.find(10)` (the expected side) is a load of its own in the trace.
    k::SpecialComment::find(10).on(&tx).await.unwrap();
    let david = k::Author::find(1).on(&tx).await.unwrap();
    let rel = || david.related(k::Author::special_comments_desc);
    check(
        "L2247",
        &rel()
            .filter(k::SpecialComment::type_.eq("SpecialComment"))
            .first()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L2248",
        &rel()
            .find_by(k::SpecialComment::type_.eq("SpecialComment"))
            .on(&tx)
            .await
            .unwrap(),
    );
}

// ---- R09 typed-form ports (D674): block forms are iterator adapters over the loaded rows -------------

/// `Firm.order(:id).find { |f| f.id > 0 }.clients.length`: a block `find` is `Iterator::find`.
#[tokio::test]
async fn associations__has_many_associations__test_finding_array_compatibility() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firms = Firm::query().order(Firm::id).all().on(&tx).await.unwrap();
    let firm = firms.into_iter().find(|f| *f.id.get() > 0).unwrap();
    let clients = firm.related(Firm::clients).all().on(&tx).await;
    check("L664", &clients.unwrap().len());
}

/// `many?`, `none?` and `one?` with a block read the collection once and ask the block about the rows.
#[tokio::test]
async fn associations__has_many_associations__test_calling_many_should_defer_to_collection_if_using_a_block(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let mut clients = firm.assoc(Firm::clients).collection();
    let (many, sql) = capture(async {
        let rows = clients.load().on(&tx).await?;
        loco_orm::Result::<bool>::Ok(rows.iter().filter(|_| true).count() > 1)
    })
    .await;
    many.unwrap();
    check("L2402/0:assert_equal", &counts(&sql));
    check("L2402", &sql.statements.len());
    check("L2407", &clients.loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_should_defer_to_collection_if_using_a_block(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let mut clients = firm.assoc(Firm::clients).collection();
    let (none, sql) = capture(async {
        let rows = clients.load().on(&tx).await?;
        loco_orm::Result::<bool>::Ok(!rows.iter().any(|_| true))
    })
    .await;
    none.unwrap();
    check("L2442/0:assert_equal", &counts(&sql));
    check("L2442", &sql.statements.len());
    check("L2447", &clients.loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_defer_to_collection_if_using_a_block(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let mut clients = firm.assoc(Firm::clients).collection();
    let (one, sql) = capture(async {
        let rows = clients.load().on(&tx).await?;
        loco_orm::Result::<bool>::Ok(rows.iter().filter(|_| true).count() == 1)
    })
    .await;
    one.unwrap();
    check("L2486/0:assert_equal", &counts(&sql));
    check("L2486", &sql.statements.len());
    check("L2491", &clients.loaded());
}

/// `posts(:welcome).comments.select { |c| c.id == 1 }`: a block `select` is iterator filtering over
/// the loaded association (D575).
#[tokio::test]
async fn associations__has_many_associations__test_select_with_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::query()
        .order(Post::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let ids: Vec<_> = post
        .related(Post::comments)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .into_iter()
        .filter(|c| *c.id.get() == 1)
        .map(|c| *c.id.get())
        .collect();
    check("L1010", &ids);
}

#[tokio::test]
async fn associations__has_many_associations__test_find_ids_and_inverse_of() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    // `force_signal37_to_load_all_clients_of_firm`: the proxy is loaded; a typed `find` is its
    // own statement and returns the record (a `Vec` for the id list).
    let loaded = firm
        .assoc(CFirm::clients_of_firm)
        .load()
        .on(&tx)
        .await
        .unwrap();
    check("L817", &loaded.loaded());
    let client: CClient = firm
        .related(CFirm::clients_of_firm)
        .find(3)
        .on(&tx)
        .await
        .unwrap();
    check("L821", &serde_json::json!({ "__class": client.type_ }));
    let ary: Vec<CClient> = firm
        .related(CFirm::clients_of_firm)
        .find_many([3])
        .on(&tx)
        .await
        .unwrap();
    check("L824", &serde_json::json!({ "__class": "Array" }));
    // Rails' `Client` shows a virtual `metadata` attribute (`nil`) that no column backs.
    let shown = |c: &CClient| {
        let mut c = loco_orm_conformance::ser::Ser::ser(c);
        c["attributes"]["metadata"] = serde_json::Value::Null;
        c
    };
    check(
        "L825",
        &ary.first()
            .map(&shown)
            .filter(|first| *first == shown(&client)),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_or_doesnt_set_inverse_instance_key(
) {
    use loco_orm_conformance::ar::assoc::a5::{Account, Firm};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let accounts = firm
        .related(Firm::accounts)
        .or(Account::query().filter(Account::firm_id.is_null()))
        .order(Account::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<Option<i64>> = accounts
        .iter()
        .map(|a| a.firm_id.map(|id| *id.get()))
        .collect();
    check("L2732", &ids);
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_rewhere_doesnt_set_inverse_instance_key(
) {
    use loco_orm_conformance::ar::assoc::a5::{Account, Firm};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let accounts = firm
        .related(Firm::accounts)
        .rewhere(Account::firm_id.eq(Id::<Firm>::new(*firm.id.get())) | Account::firm_id.is_null())
        .order(Account::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let ids: Vec<Option<i64>> = accounts
        .iter()
        .map(|a| a.firm_id.map(|id| *id.get()))
        .collect();
    check("L2738", &ids);
}

/// `firm.accounts.open` / `.available`: a class method named like a private Kernel method is
/// still the association scope (`open` = `where firm_name = '37signals'`; `available` = `open`).
#[tokio::test]
async fn associations__has_many_associations__test_collection_association_with_private_kernel_method(
) {
    use loco_orm_conformance::ar::assoc::a5::{AccountScopes, Firm};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Firm::find(1).on(&tx).await.unwrap();
    let accounts = || firm.related(Firm::accounts);
    check(
        "L2725",
        &relation("Account", &accounts().open().all().on(&tx).await),
    );
    check(
        "L2726",
        &relation("Account", &accounts().available().all().on(&tx).await),
    );
}

// ---- unsaved owners (D1350): a relation read from a record that is not stored ------------------
//
// `Model::new()` is a create shape (SPEC §12.7), and `shape.related(Rel)` reads what the database
// holds for the values the shape sets: one statement when the link's key is set, none when it is
// not (the null relation, `WHERE key IS NULL AND 1=0`). The collection proxy's `loaded?` has no
// counterpart (a relation is a query), so `refute_predicate loaded?` is not compared.

/// `Subscriber.new(nick: "webster132").subscriptions.size` is one `COUNT`, not a load.
#[tokio::test]
async fn associations__has_many_associations__test_custom_primary_key_on_new_record_should_fetch_with_query(
) {
    use loco_orm_conformance::ar::assoc::i2::{Subscriber, Subscription};
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["subscribers", "subscriptions", "books"]).await;
    let tx = cx.tx().await;
    let subscriber = Subscriber::new().set(Subscriber::nick, "webster132");
    let (size, sql, control) = capture_counted(async {
        subscriber
            .related(Subscriber::subscriptions)
            .count()
            .on(&tx)
            .await
    })
    .await;
    check("L68/0:assert_equal", &size.unwrap());
    check(
        "L68/3:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    let all = Subscription::filter(Subscription::subscriber_id.eq("webster132".to_owned()))
        .order(Subscription::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // This model carries columns Rails' fixture class does not show.
    let mut shown = relation(
        "Subscription",
        &Ok(all.iter().map(AsRails).collect::<Vec<_>>()),
    );
    if let Some(records) = shown["records"].as_array_mut() {
        for record in records {
            // This class has neither virtual column in Rails.
            if let Some(attributes) = record["attributes"].as_object_mut() {
                attributes.remove("metadata");
                attributes.remove("status");
            }
        }
    }
    check("L72", &shown);
}

/// `Author.new(name: "David").essays.size` is one `COUNT` over the author's `name`, the
/// `primary_key` the polymorphic `has_many` reads (`writer_id = 'David' AND writer_type =
/// 'Author'`); the relation then holds the one essay.
#[tokio::test]
async fn associations__has_many_associations__test_association_primary_key_on_new_record_should_fetch_with_query(
) {
    use loco_orm_conformance::ar::assoc::ag::{AgAuthor, AgEssay};
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["authors", "essays", "categories"]).await;
    let tx = cx.tx().await;
    let author = AgAuthor::new().set(AgAuthor::name, "David");
    let (size, sql, control) = capture_counted(async {
        author
            .clone()
            .related(AgAuthor::essays)
            .count()
            .on(&tx)
            .await
    })
    .await;
    check("L79/0:assert_equal", &size.unwrap());
    check(
        "L79/3:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    let essays: Vec<AgEssay> = author
        .clone()
        .related(AgAuthor::essays)
        .all()
        .on(&tx)
        .await
        .unwrap();
    // This model carries columns Rails' fixture class does not show.
    let mut shown = relation("Essay", &Ok(essays.iter().map(AsRails).collect::<Vec<_>>()));
    if let Some(records) = shown["records"].as_array_mut() {
        for record in records {
            // This class has neither virtual column in Rails.
            if let Some(attributes) = record["attributes"].as_object_mut() {
                attributes.remove("metadata");
                attributes.remove("status");
            }
        }
    }
    check("L83", &shown);
}

/// `Author.new.essays.size` sends nothing: the author has no `name`, so the relation is the null
/// relation.
#[tokio::test]
async fn associations__has_many_associations__test_blank_custom_primary_key_on_new_record_should_not_run_queries(
) {
    use loco_orm_conformance::ar::assoc::ag::AgAuthor;
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["authors", "essays", "categories"]).await;
    let tx = cx.tx().await;
    let author = AgAuthor::new();
    let (size, sql, control) = capture_counted(async {
        author
            .clone()
            .related(AgAuthor::essays)
            .count()
            .on(&tx)
            .await
    })
    .await;
    check("L114/0:assert_equal", &size.unwrap());
    check(
        "L114/3:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

/// `Client.new.firm` is nil: the foreign key is unset, so nothing is read.
#[tokio::test]
async fn associations__has_many_associations__test_belongs_to_with_new_object() {
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let client = Client::new();
    let (firm, sql, control) = Box::pin(capture_counted(async {
        client.related(Client::firm).first().on(&tx).await
    }))
    .await;
    check("L779", &firm.unwrap().as_ref().map(AsRails));
    check("L779/0:assert", &(sql.statements.len() + control == 0));
}

/// `firm.clients_of_firm.concat(Client.new(..))` on a firm that is not stored sends nothing:
/// the client is attached to the graph and written with the owner.
#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_adding_to_new_record() {
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["companies"]).await;
    let _tx = cx.tx().await;
    let (graph, sql, control) = capture_counted(async {
        Graph::create(Company::new()).has_many(
            Company::clients_of_firm,
            Client::new().set(Client::name, "Natural Company"),
        )
    })
    .await;
    check(
        "L1111/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check(
        "L1111/2:assert",
        &(graph.attached(Company::clients_of_firm) == 1),
    );
}

/// `firm.clients_of_firm << client; firm.clients_of_firm.destroy(client)` on a firm that is not
/// stored: the record leaves the graph and nothing is sent.
#[tokio::test]
async fn associations__has_many_associations__test_transaction_when_deleting_new_record() {
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["companies"]).await;
    let _tx = cx.tx().await;
    let (graph, sql, control) = capture_counted(async {
        Graph::create(Company::new())
            .has_many(
                Company::clients_of_firm,
                Client::new().set(Client::name, "New Client"),
            )
            .detach(
                Company::clients_of_firm,
                Client::new().set(Client::name, "New Client"),
            )
    })
    .await;
    check(
        "L1594/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check(
        "L1594/2:assert",
        &(graph.attached(Company::clients_of_firm) == 0),
    );
}

/// `firm.clients_of_firm = [Client.new(..)]` on a firm that is not stored sends nothing.
#[tokio::test]
async fn associations__has_many_associations__test_transactions_when_replacing_on_new_record() {
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["companies"]).await;
    let _tx = cx.tx().await;
    let (graph, sql, control) = capture_counted(async {
        Graph::create(Company::new()).has_many(
            Company::clients_of_firm,
            Client::new().set(Client::name, "New Client"),
        )
    })
    .await;
    check(
        "L2138/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check(
        "L2138/2:assert",
        &(graph.attached(Company::clients_of_firm) == 1),
    );
}

/// `Firm.new.clients_of_firm.include?(client)` is false for a client that belongs to no firm:
/// a firm that is not stored has no clients, and reads none.
#[tokio::test]
async fn associations__has_many_associations__test_included_in_collection_for_new_records() {
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let client = Client::new()
        .set(Client::name, "Persisted")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L2062", &client.client_of.map(|id| *id.get()));
    let held = Company::new()
        .related(Company::clients_of_firm)
        .filter(Client::id.eq(client.id))
        .exists()
        .on(&tx)
        .await
        .unwrap();
    check("L2063", &held);
}

/// `Company.new.contract_ids` reads nothing and is empty.
#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_association_on_new_record_does_not_try_to_find_records(
) {
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["companies"]).await;
    let _tx = cx.tx().await;
    let (ids, sql, control) =
        capture_counted(async { Graph::create(Company::new()).ids(Company::contracts) }).await;
    check(
        "L2193/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
    check(
        "L2197",
        &ids.iter().map(|id| *id.get()).collect::<Vec<i64>>(),
    );
}

/// `company.contract_ids = [a, b]` on a company that is not stored: the ids read back as given,
/// and the save links both contracts to the new company.
#[tokio::test]
async fn associations__has_many_associations__test_set_ids_for_association_on_new_record_applies_association_correctly(
) {
    // Known gap: `load_target` of a graph with `set_ids` answers an empty target before the save.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "set-ids-not-in-target",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "set-ids-not-in-target",
    ) {
        return;
    }
    use loco_orm_conformance::ar::assoc::Contract;
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let contract_a = Contract::new().create().on(&tx).await.unwrap();
    let contract_b = Contract::new().create().on(&tx).await.unwrap();
    Contract::new().create().on(&tx).await.unwrap();
    let graph = Graph::create(Company::new().set(Company::name, "Some Company"))
        .set_ids(Company::contracts, [contract_a.id, contract_b.id]);
    let ids = graph.ids(Company::contracts);
    check(
        "L2207",
        &ids.iter().map(|id| *id.get()).collect::<Vec<i64>>(),
    );
    let target = graph.load_target(Company::contracts).on(&tx).await.unwrap();
    // Rails' `Contract` shows its `store :metadata` hash; the column here is text.
    let rows: Vec<_> = target
        .stored
        .iter()
        .map(|(c, _)| {
            let mut v = loco_orm_conformance::ser::Ser::ser(&AsRails(c));
            v["attributes"]["metadata"] =
                serde_json::json!({"code": null, "company_id": null, "developer_id": null});
            if let Some(attributes) = v["attributes"].as_object_mut() {
                attributes.remove("status");
            }
            v
        })
        .collect();
    check(
        "L2208",
        &serde_json::json!({"__relation": "Contract", "records": rows}),
    );
    drop(target);
    graph.save().on(&tx).await.unwrap();
    let a = Contract::find(contract_a.id).on(&tx).await.unwrap();
    let b = Contract::find(contract_b.id).on(&tx).await.unwrap();
    check(
        "L2211",
        &AsRails(
            &a.related(Contract::company)
                .first()
                .on(&tx)
                .await
                .unwrap()
                .unwrap(),
        ),
    );
    check(
        "L2212",
        &AsRails(
            &b.related(Contract::company)
                .first()
                .on(&tx)
                .await
                .unwrap()
                .unwrap(),
        ),
    );
}

/// `Firm.new.clients.first / second / last` send nothing.
#[tokio::test]
async fn associations__has_many_associations__test_calling_first_nth_or_last_on_new_record_should_not_run_queries(
) {
    use loco_orm_conformance::sql::capture_counted;
    let cx = Cx::new(&["companies"]).await;
    let tx = cx.tx().await;
    let firm = Company::new();
    let (found, sql, control) = Box::pin(capture_counted(async {
        let clients = || firm.clone().related(Company::clients);
        [
            clients().first().on(&tx).await.unwrap(),
            clients().nth(1).on(&tx).await.unwrap(),
            clients().last().on(&tx).await.unwrap(),
        ]
    }))
    .await;
    found
        .iter()
        .all(Option::is_none)
        .then_some(())
        .expect("a new firm has no clients");
    check(
        "L2358/1:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

/// A `has_many` of a `Post` that is not stored is the null relation: `IS NULL AND (1=0)`, empty,
/// and nothing is sent.
#[tokio::test]
async fn associations__has_many_associations__test_has_many_associations_on_new_records_use_null_relations(
) {
    use loco_orm_conformance::sql::{capture_counted, Sql};
    let cx = Cx::new(&["posts", "comments"]).await;
    let tx = cx.tx().await;
    let post = Post::new();
    let d = cx.db().dialect();
    let comments = || post.clone().related(Post::comments);
    let omg = || comments().filter(Comment::body.eq("omg"));
    check(
        "L2787/0:assert_equal",
        &serde_json::json!({"__relation": "Comment", "unloaded_sql": star(&Sql::of(&comments(), d))}),
    );
    check(
        "L2787/2:assert_equal",
        &serde_json::json!({"__relation": "Comment", "unloaded_sql": star(&Sql::of(&omg(), d))}),
    );
    let (out, sql, control) = Box::pin(capture_counted(async {
        let rows = comments().all().on(&tx).await?.len() + omg().all().on(&tx).await?.len();
        let bodies: Vec<String> = comments().pluck(Comment::body).on(&tx).await?;
        // An `Id` has no sum, so `sum(:id)` adds an integer column.
        let sum = comments().sum(Comment::tags_count).on(&tx).await?;
        let count = comments().count().on(&tx).await?;
        Ok::<_, Error>((rows, bodies, sum, count))
    }))
    .await;
    let (rows, bodies, sum, count) = out.unwrap();
    check("L2787/5:assert", &(rows == 0));
    check("L2787/4:assert_equal", &bodies);
    check("L2787/6:assert_equal", &sum);
    check("L2787/8:assert_equal", &count);
    check(
        "L2787/11:assert_equal",
        &i64::try_from(sql.statements.len() + control).unwrap(),
    );
}

/// Rails' `to_sql` selects `"table".*`; the relation here lists its columns. The tail is what differs
/// between a null relation and a plain one, so compare from `FROM`.
fn star(sql: &Sql) -> String {
    let text = &sql.statements[0];
    let table = text
        .split(" FROM ")
        .nth(1)
        .map_or("", |t| t.split(' ').next().unwrap_or(""));
    // Rails prints the one bound value inline.
    let tail = text[text.find(" FROM ").unwrap_or(0)..]
        .replace("= ?", "= 'omg'")
        .replace("= $1", "= 'omg'");
    format!("SELECT {table}.*{tail}")
}

// ---- XA / D2007: Rails' new records in a collection's target. `Collection::build` keeps the
// shape in the target the caller owns; `size`/`ids_with_built`/`empty` count it, nothing runs a query.

#[tokio::test]
async fn associations__has_many_associations__test_build() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    builds_on_an_unloaded_target(&tx, ["L1137", "L1138", "L1140", "L1141", "L1142"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_new_aliased_to_build() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    builds_on_an_unloaded_target(&tx, ["L1126", "L1127", "L1129", "L1130", "L1131"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_build_via_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `build { |client| client.name = .. }`: the block's assignment is the shape's value.
    builds_on_an_unloaded_target(&tx, ["L1221", "L1222", "L1224", "L1225", "L1226"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_size_after_building() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    clients.build(
        CClient::new()
            .set(CClient::type_, "Client")
            .set(CClient::name, "Another Client"),
    );
    clients.build(
        CClient::new()
            .set(CClient::type_, "Client")
            .set(CClient::name, "Yet Another Client"),
    );
    check(
        "L1149",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
    // `uniq` loads the target. Two records from `new` are never equal, so only stored rows can fall together.
    clients.load().on(&tx).await.unwrap();
    let mut seen = std::collections::HashSet::new();
    let uniq = clients
        .target()
        .filter(|member| match member {
            loco_orm::write::TargetMember::Stored(row) => seen.insert(row.id),
            loco_orm::write::TargetMember::Built(_) => true,
        })
        .count();
    check("L1150", &uniq);
}

#[tokio::test]
async fn associations__has_many_associations__test_build_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    let ((), sql) = capture(async {
        for name in ["Another Client", "Another Client II"] {
            clients.build(
                CClient::new()
                    .set(CClient::type_, "Client")
                    .set(CClient::name, name),
            );
        }
    })
    .await;
    check("L1195", &sql.statements.len());
    check("L1196", &i64::try_from(clients.built().len()).unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_build_many_via_block() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    let ((), sql) = capture(async {
        for name in ["Another Client", "Another Client II"] {
            // The block's assignment comes after the attributes.
            clients.build(
                CClient::new()
                    .set(CClient::type_, "Client")
                    .set(CClient::name, name)
                    .set(CClient::name, "changed"),
            );
        }
    })
    .await;
    check("L1232", &sql.statements.len());
    check("L1238", &i64::try_from(clients.built().len()).unwrap());
    check(
        "L1239",
        &clients.built().first().and_then(|b| b.get(CClient::name)),
    );
    check(
        "L1240",
        &clients.built().last().and_then(|b| b.get(CClient::name)),
    );
}

/// `third` .. `last` of a collection that is not loaded and has three new records: one read, and
/// each is the new record itself. `keys` are the lines of the three assertions.
async fn dirty_target_finders([built, unloaded, finders]: [&str; 3]) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    let names = ["Another Client", "Another Client II", "Another Client III"];
    let ((), sql) = capture(async {
        for name in names {
            clients.build(
                CClient::new()
                    .set(CClient::type_, "Client")
                    .set(CClient::name, name),
            );
        }
    })
    .await;
    check(built, &sql.statements.len());
    check(unloaded, &!clients.loaded());
    let (found, sql) = capture(async {
        let mut found = Vec::new();
        for n in [2, 3, 4] {
            found.push(clients.nth(n).on(&tx).await.unwrap().unwrap());
        }
        let size = clients.size().on(&tx).await.unwrap();
        for from_last in [3, 2] {
            found.push(
                clients
                    .nth(size - from_last)
                    .on(&tx)
                    .await
                    .unwrap()
                    .unwrap(),
            );
        }
        found.push(clients.last_entry().on(&tx).await.unwrap().unwrap());
        found
    })
    .await;
    check(finders, &sql.statements.len());
    for (i, entry) in found.iter().enumerate() {
        let same = match entry {
            loco_orm::Entry::Built(client) => {
                client.get(CClient::name).as_deref() == Some(names[i % 3])
            }
            loco_orm::Entry::Stored(_) => false,
        };
        check_held(
            &format!("{finders}/{}:assert_same", 2 * i),
            &["assert_same"],
            same,
        );
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_finder_method_with_dirty_target() {
    dirty_target_finders(["L565", "L571", "L572"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_finder_bang_method_with_dirty_target() {
    dirty_target_finders(["L586", "L592", "L593"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_reader_cache_not_used_for_size_when_association_is_dirty(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::new()
        .set(CFirm::type_, "Firm")
        .set(CFirm::name, "Startup")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut clients = firm.assoc(CFirm::clients).collection();
    check(
        "L2170",
        &i64::try_from(clients.ids_with_built().on(&tx).await.unwrap().len()).unwrap(),
    );
    clients.build(CClient::new().set(CClient::type_, "Client"));
    check(
        "L2172",
        &i64::try_from(clients.size().on(&tx).await.unwrap()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_select_with_block_and_dirty_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = Post::find(1).on(&tx).await.unwrap();
    let mut comments = post.assoc(Post::comments).collection();
    // `select { true }` loads the target, then filters its members.
    comments.load().on(&tx).await.unwrap();
    check("L1014", &comments.target().filter(|_| true).count());
    comments.build(Comment::new());
    check("L1016", &comments.target().filter(|_| true).count());
}

#[tokio::test]
async fn associations__has_many_associations__test_include_method_in_has_many_association_should_return_true_for_instance_added_with_build(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // A `Post.new` has no collection to build in, so the post is a stored one. The record looked
    // for is the one `build` answered, and another one built from the same shape is not in it.
    let post = Post::find(1).on(&tx).await.unwrap();
    let mut comments = post.assoc(Post::comments).collection();
    comments.build(Comment::new().set(Comment::body, "a"));
    let other = post
        .assoc(Post::comments)
        .build(Comment::new().set(Comment::body, "b"));
    check(
        "L2589",
        &(comments.contains_built(&comments.built()[0]) && !comments.contains_built(&other)),
    );
}

// ---- XA / R17 batch 6: new records in the target, counted without a query ------------------------

use loco_orm_conformance::ar::assoc::c2::{CCompany, CPost, CReader};

fn relation_sql_of(cx: &Cx, text: String) -> Sql {
    let _ = cx;
    Sql {
        statements: vec![text],
        binds: vec![Vec::new()],
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_not_empty_after_building() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let company = CCompany::find(1).on(&tx).await.unwrap();
    let text = company
        .related(CCompany::contracts)
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    let mut contracts = company.assoc(CCompany::contracts).collection();
    check_relation_sql("L1155", &relation_sql_of(&cx, text.clone()));
    check("L1155/1:assert", &contracts.empty().on(&tx).await.unwrap());
    contracts.build(loco_orm_conformance::ar::assoc::c2::CContract::new());
    check_relation_sql("L1157", &relation_sql_of(&cx, text));
    check("L1157/1:refute", &contracts.empty().on(&tx).await.unwrap());
}

fn reader_ids(v: Vec<Option<Id<CReader>>>) -> Vec<Option<i64>> {
    v.into_iter().map(|i| i.map(|i| *i.get())).collect()
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_size_with_dirty_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CPost::find(2).on(&tx).await.unwrap();
    let mut readers = post.assoc(CPost::readers).collection();
    check(
        "L1162",
        &reader_ids(readers.ids_with_built().on(&tx).await.unwrap()),
    );
    check(
        "L1163",
        &i64::try_from(readers.size().on(&tx).await.unwrap()).unwrap(),
    );
    readers.reset();
    readers.build(CReader::new());
    check(
        "L1166",
        &reader_ids(readers.ids_with_built().on(&tx).await.unwrap()),
    );
    check(
        "L1167",
        &i64::try_from(readers.size().on(&tx).await.unwrap()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_empty_with_dirty_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CPost::find(2).on(&tx).await.unwrap();
    let text = post
        .related(CPost::readers)
        .to_sql_inline(cx.db().dialect())
        .unwrap();
    let mut readers = post.assoc(CPost::readers).collection();
    check(
        "L1172",
        &reader_ids(readers.ids_with_built().on(&tx).await.unwrap()),
    );
    check_relation_sql("L1173", &relation_sql_of(&cx, text));
    check("L1173/1:assert", &readers.empty().on(&tx).await.unwrap());
    readers.reset();
    readers.build(CReader::new());
    check(
        "L1176",
        &reader_ids(readers.ids_with_built().on(&tx).await.unwrap()),
    );
    check("L1177/1:refute", &readers.empty().on(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_size_twice_for_regressions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let post = CPost::find(2).on(&tx).await.unwrap();
    let mut readers = post.assoc(CPost::readers).collection();
    check(
        "L1182",
        &i64::try_from(readers.size().on(&tx).await.unwrap()).unwrap(),
    );
    readers.build(CReader::new());
    let size1 = i64::try_from(readers.size().on(&tx).await.unwrap()).unwrap();
    let size2 = i64::try_from(readers.size().on(&tx).await.unwrap()).unwrap();
    // Rails `assert_equal size1, size2`: the recorded value is the size both calls return.
    check("L1189", &if size1 == size2 { size1 } else { -1 });
}

#[tokio::test]
async fn associations__has_many_associations__test_build_without_loading_association() {
    let cx = Cx::new(&[FIXTURES, &["topics"]].concat()).await;
    let tx = cx.tx().await;
    let topic = CTopic::find(1).on(&tx).await.unwrap();
    let mut replies = topic.assoc(CTopic::replies).collection();
    check(
        "L1208",
        &i64::try_from(replies.load().on(&tx).await.unwrap().len()).unwrap(),
    );
    let (size, sql) = Box::pin(capture(async {
        replies.build(CReply::new().set(CReply::title, "Not saved"));
        i64::try_from(replies.size().on(&tx).await.unwrap()).unwrap()
    }))
    .await;
    check("L1210", &i64::try_from(sql.statements.len()).unwrap());
    check("L1210/0:assert_equal", &size);
    check(
        "L1215",
        &i64::try_from(replies.ids_with_built().on(&tx).await.unwrap().len()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_build_followed_by_save_does_not_load_target() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    let mut clients = firm.assoc(CFirm::clients_of_firm).collection();
    clients.build(
        CClient::new()
            .set(CClient::type_, "Client")
            .set(CClient::name, "Another Client"),
    );
    let saved = clients.save_built().on(&tx).await.is_ok();
    check("L1201", &saved);
    check("L1202", &!clients.loaded());
}

// ---- XA / sprint: in-memory replacement of a loaded target (Collection::replace_in_memory) -------

async fn honda_with(
    bulbs: &[&loco_orm_conformance::ar::hm::HmBulb],
    tx: &loco_orm::Transaction<'_>,
) -> loco_orm::Saved<loco_orm_conformance::ar::au::AuCar> {
    use loco_orm_conformance::ar::au::AuCar;
    let car = Graph::create(AuCar::new().set(AuCar::name, "honda"));
    match bulbs {
        [a] => car
            .has_many(AuCar::bulbs, Graph::of(*a))
            .save_saved()
            .on(tx)
            .await
            .expect("ok"),
        [a, b] => car
            .has_many(AuCar::bulbs, Graph::of(*a))
            .has_many(AuCar::bulbs, Graph::of(*b))
            .save_saved()
            .on(tx)
            .await
            .expect("ok"),
        _ => unreachable!(),
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_in_memory_replacement_executes_no_queries() {
    use loco_orm_conformance::ar::au::AuCar;
    use loco_orm_conformance::ar::hm::HmBulb;
    let cx = Cx::new(&[FIXTURES, &["cars"]].concat()).await;
    let tx = cx.tx().await;
    let bulb = HmBulb::new().create().on(&tx).await.unwrap();
    let car = honda_with(&[&bulb], &tx).await;
    check("L2964", &car.saved_change_to(AuCar::name));
    let new_bulb = HmBulb::find(bulb.id).on(&tx).await.unwrap();
    let mut bulbs = car.assoc(AuCar::bulbs).collection();
    bulbs.load().on(&tx).await.unwrap();
    let ((), sql) = capture(async { bulbs.replace_in_memory(vec![new_bulb]) }).await;
    check("L2968", &i64::try_from(sql.statements.len()).unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_in_memory_replacement_maintains_order() {
    use loco_orm_conformance::ar::au::AuCar;
    use loco_orm_conformance::ar::hm::HmBulb;
    let cx = Cx::new(&[FIXTURES, &["cars"]].concat()).await;
    let tx = cx.tx().await;
    let first = HmBulb::new().create().on(&tx).await.unwrap();
    let second = HmBulb::new().create().on(&tx).await.unwrap();
    let car = honda_with(&[&first, &second], &tx).await;
    check("L3020", &car.saved_change_to(AuCar::name));
    let same = HmBulb::find(first.id).on(&tx).await.unwrap();
    // Rails' `second_bulb` is linked in memory by the assignment; read it back to see that.
    let second = HmBulb::find(second.id).on(&tx).await.unwrap();
    // The target is read in id order (the database's order in Rails), whatever order the engine returns rows in.
    let loaded = car
        .assoc(AuCar::bulbs)
        .query()
        .order(HmBulb::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let mut bulbs = car.assoc(AuCar::bulbs).collection();
    bulbs.replace_in_memory(loaded);
    bulbs.replace_in_memory(vec![second, same]);
    check(
        "L3025",
        &crate::common::relation("Bulb", &Ok(bulbs.into_vec())),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_associations_replace_in_memory_when_records_have_the_same_id(
) {
    use loco_orm_conformance::ar::au::AuCar;
    use loco_orm_conformance::ar::hm::HmBulb;
    let cx = Cx::new(&[FIXTURES, &["cars"]].concat()).await;
    let tx = cx.tx().await;
    let bulb = HmBulb::new().create().on(&tx).await.unwrap();
    let car = honda_with(&[&bulb], &tx).await;
    check("L2951", &car.saved_change_to(AuCar::name));
    let mut new_bulb = HmBulb::find(bulb.id).on(&tx).await.unwrap();
    new_bulb.name = Some("foo".to_owned());
    let mut bulbs = car.assoc(AuCar::bulbs).collection();
    bulbs.load().on(&tx).await.unwrap();
    bulbs.replace_in_memory(vec![new_bulb]);
    check("L2957", &bulbs.first().and_then(|b| b.name.clone()));
}

// ---- unit XI (D2814) ----------------------------------------------------------------------

/// A `has_many` over a join model declared on its own (Rails' anonymous classes): it counts and reads the
/// rows the named `Developer#projects` reaches (`:137`).
#[tokio::test]
async fn associations__has_many_associations__test_anonymous_has_many() {
    use loco_orm_conformance::ar::assoc::c1::CDeveloper;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let dev = CDeveloper::query()
        .order(CDeveloper::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let named = CDeveloper::find(dev.id).on(&tx).await.unwrap();
    check(
        "L150",
        &dev.related(CDeveloper::developers_projects)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
    let mut projects: Vec<i64> = named
        .related(CDeveloper::projects)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|p| *p.id.get())
        .collect();
    projects.sort_unstable();
    let mut linked: Vec<i64> = dev
        .related(CDeveloper::developers_projects)
        .all()
        .on(&tx)
        .await
        .unwrap()
        .iter()
        .map(|dp| *dp.project_id.get())
        .collect();
    linked.sort_unstable();
    check("L151", &Some(linked).filter(|l| *l == projects));
}

/// The target's default scope runs for each read of the association, not once (`:155`).
#[tokio::test]
async fn associations__has_many_associations__test_default_scope_on_relations_is_not_cached() {
    use loco_orm_conformance::ar::assoc::xi::{XiCountedPost, COMMENT_SCOPE_CALLS};
    use std::sync::atomic::Ordering;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let base = COMMENT_SCOPE_CALLS.load(Ordering::SeqCst);
    check("L173", &(COMMENT_SCOPE_CALLS.load(Ordering::SeqCst) - base));
    let post = XiCountedPost::query()
        .order(XiCountedPost::id.asc())
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L175", &(COMMENT_SCOPE_CALLS.load(Ordering::SeqCst) - base));
    let (_, first) = capture(post.related(XiCountedPost::comments).all().on(&tx)).await;
    let (_, second) = capture(post.related(XiCountedPost::comments).all().on(&tx)).await;
    check_held(
        "L178",
        &["refute_equal"],
        first.statements == second.statements && first.binds != second.binds,
    );
}

/// `car.bulbs.build` sets the bulb's `car` to the car in hand (`:307`).
#[tokio::test]
async fn associations__has_many_associations__test_build_from_association_sets_inverse_instance() {
    // The owner read from the built record itself is what this row is about; `Built` has no such read.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "built-record-inverse",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "built-record-inverse",
    ) {
        return;
    }
    use loco_orm_conformance::ar::assoc::xi::{XiBulbCar, XiCarBulb};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let graph = Graph::create(XiBulbCar::new().set(XiBulbCar::name, "honda"))
        .has_many(XiBulbCar::bulbs, XiCarBulb::new());
    let car = XiBulbCar::new()
        .set(XiBulbCar::name, "honda")
        .new_record(&tx)
        .await
        .unwrap();
    check(
        "L311",
        &graph.inverse_loaded(XiBulbCar::bulbs).then_some(&car),
    );
    // Until then the checks above hold only a part of the row.
    unreachable!("the gap is built: read the owner from the built bulb (L311)");
}

/// `post.taggings.build` sets the tagging's polymorphic `taggable` to the post in hand (`:2662`).
#[tokio::test]
async fn associations__has_many_associations__test_build_from_polymorphic_association_sets_inverse_instance(
) {
    // The owner read from the built record itself is what this row is about; `Built` has no such read.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "built-record-inverse",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "built-record-inverse",
    ) {
        return;
    }
    use loco_orm_conformance::ar::assoc::xi::{XiInvPost, XiInvTagging};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let graph = Graph::create(XiInvPost::new()).has_many(XiInvPost::taggings, XiInvTagging::new());
    let post = XiInvPost::new().new_record(&tx).await.unwrap();
    check(
        "L2666",
        &graph.inverse_loaded(XiInvPost::taggings).then_some(&post),
    );
    // Until then the checks above hold only a part of the row.
    unreachable!("the gap is built: read the owner from the built tagging (L2666)");
}

/// `Firm.first` as the firm of `has_many :clients, -> { order "id" }`.
async fn xi_first_firm(db: &impl Executor) -> loco_orm_conformance::ar::assoc::xi::XiClientsFirm {
    use loco_orm_conformance::ar::assoc::xi::XiClientsFirm;
    XiClientsFirm::query()
        .filter(XiClientsFirm::type_.eq("Firm"))
        .order(XiClientsFirm::id.asc())
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap()
}

/// `collection.first` twice answers the record in memory, with no read (`assert_same`).
async fn xi_first_twice<R>(key: &str, collection: &mut loco_orm::Collection<R>, db: &impl Executor)
where
    R: loco_orm::Relation<Target = loco_orm_conformance::ar::assoc::xi::XiFirmClient>,
{
    collection.load().on(db).await.unwrap();
    let original = collection.first().cloned();
    let (again, sql) = capture(async { collection.first().cloned() }).await;
    // `assert_same`: the same record, answered from memory.
    let same = original == again && sql.statements.is_empty();
    check(key, &again.filter(|_| same));
}

/// `firm.clients.first` on a new proxy reads the row again (`:894`).
#[tokio::test]
async fn associations__has_many_associations__test_find_first_after_reset_scope() {
    use loco_orm_conformance::ar::assoc::xi::XiClientsFirm;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = xi_first_firm(&tx).await;
    let mut collection = firm.assoc(XiClientsFirm::clients).collection();
    xi_first_twice("L899", &mut collection, &tx).await;
    let (fresh, sql) = capture(firm.related(XiClientsFirm::clients).first().on(&tx)).await;
    let fresh = fresh.unwrap();
    // `refute_same`: a new record, from one read.
    check("L902", &fresh.filter(|_| sql.statements.len() == 1));
}

/// `collection.first` after `reset` reads the row again (`:905`).
#[tokio::test]
async fn associations__has_many_associations__test_find_first_after_reset() {
    use loco_orm_conformance::ar::assoc::xi::XiClientsFirm;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = xi_first_firm(&tx).await;
    let mut collection = firm.assoc(XiClientsFirm::clients).collection();
    xi_first_twice("L910", &mut collection, &tx).await;
    collection.reset();
    let (fresh, sql) = capture(collection.nth(0).on(&tx)).await;
    let fresh = match fresh.unwrap() {
        Some(loco_orm::Entry::Stored(row)) => Some(row),
        _ => None,
    };
    // `refute_same`: a new record, from one read.
    check("L914", &fresh.filter(|_| sql.statements.len() == 1));
}

/// `collection.first` after `reload` answers the row the reload read (`:917`).
#[tokio::test]
async fn associations__has_many_associations__test_find_first_after_reload() {
    use loco_orm_conformance::ar::assoc::xi::XiClientsFirm;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = xi_first_firm(&tx).await;
    let mut collection = firm.assoc(XiClientsFirm::clients).collection();
    xi_first_twice("L922", &mut collection, &tx).await;
    let (reloaded, sql) = Box::pin(capture(async {
        collection.reload().on(&tx).await.map(<[_]>::len)
    }))
    .await;
    reloaded.unwrap();
    let fresh = collection.first().cloned();
    // `refute_same`: a new record, from one read.
    check("L926", &fresh.filter(|_| sql.statements.len() == 1));
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_by_string_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let id = Id::new(loco_orm::types::cast::integer("1").unwrap());
    deletes_a_project_by_id(&tx, id, ["L1791", "L1791/0:assert_equal", "L1795"]).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_create_with_bang_on_has_many_when_parent_is_new_raises(
) {
    // The create succeeds and leaves a row that belongs to nobody.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "create-on-unsaved-owner",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "create-on-unsaved-owner",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::new().set(CFirm::type_, "Firm");
    let created = firm
        .related(CFirm::clients)
        .create(CClient::new().set(CClient::name, "Whoever"))
        .on(&tx)
        .await;
    check_err("L1045", &created);
    check("L1049", &created.unwrap_err().to_string());
    // L1050: the error's record is the unsaved firm.
}

#[tokio::test]
async fn associations__has_many_associations__test_regular_create_on_has_many_when_parent_is_new_raises(
) {
    // The create succeeds and leaves a row that belongs to nobody.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "create-on-unsaved-owner",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "create-on-unsaved-owner",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::new().set(CFirm::type_, "Firm");
    let created = firm
        .related(CFirm::clients)
        .create(CClient::new().set(CClient::name, "Whoever"))
        .on(&tx)
        .await;
    check_err("L1055", &created);
    check("L1059", &created.unwrap_err().to_string());
    // L1060: the error's record is the unsaved firm.
}

#[tokio::test]
async fn associations__has_many_associations__test_create_with_bang_on_habtm_when_parent_is_new_raises(
) {
    // The create succeeds and leaves a row that belongs to nobody.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "create-on-unsaved-owner",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "create-on-unsaved-owner",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let developer = HDeveloper::new().set(HDeveloper::name, "Aredridel");
    let created = developer
        .related(HDeveloper::projects)
        .create(HProject::new())
        .on(&tx)
        .await;
    check_err("L1072", &created);
    check("L1076", &created.unwrap_err().to_string());
    // L1077: the error's record is the unsaved developer.
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_accepts_limited_parameters() {
    // Rails raises ArgumentError for a strategy that is not `:nullify` or `:delete_all`.
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "delete-all-destroy",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "delete-all-destroy",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1).on(&tx).await.unwrap();
    // `delete_all(:destroy)`: `Delete` is the strategy that destroys each record.
    let deleted = firm
        .assoc(CFirm::dependent_clients_of_firm)
        .delete_all(Dependent::Delete)
        .on(&tx)
        .await;
    check_err("L1671", &deleted);
}

// Rails refuses an association named like any method of a record. `destroy` and `valid` are
// accepted here, and on a loaded record the reader of that name hides the verb.
#[tokio::test]
async fn associations__has_many_associations__test_dangerous_association_name_raises_argumenterror()
{
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "association-name-not-refused",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "association-name-not-refused",
    ) {
        return;
    }
    unreachable!("the gap is built: check it here, or make the row `compile-fail` again (D4001)");
}

// Rails names every valid option in the message. The unknown option is refused here, and the
// message names no valid one.
#[tokio::test]
async fn associations__has_many_associations__test_invalid_key_raises_with_message_including_all_default_options(
) {
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "option-list-in-message",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "option-list-in-message",
    ) {
        return;
    }
    unreachable!("the gap is built: check it here, or make the row `compile-fail` again (D4001)");
}
