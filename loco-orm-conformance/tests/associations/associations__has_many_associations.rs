//! `associations/has_many_associations_test.rb`.
//!
//! `firm.clients` is `firm.related(Company::clients)` (a `Query<Client>` on `firm_id`) and
//! `clients_of_firm` is the same on `client_of`; STI is not provided (R05), so `Client` is a
//! `companies` row and the `type IN (..)` predicate Rails adds is not compared. Rails'
//! collection proxy (`loaded?`, `reset`, `load_target`, `size` on a loaded target, `<<`, `=`,
//! `build`, `delete`, `destroy`) has no counterpart: a relation is a query, and a count or an
//! existence check is always its own statement (R01, GAPS-PP `collection-proxy`). Association
//! scopes with a `where("...")` string are typed `.filter(..)` / `.order_by(..)` (D66).
use crate::common::{gap, relation};
use loco_orm_conformance::ar::assoc::f2::{Car, FunkyBulb, Ship, Topic, Treasure};
use loco_orm_conformance::ar::assoc::w1::*;
use loco_orm_conformance::ar::assoc::{AsRails, Author, Client, Comment, Company, Post};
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

// ---- ports -------------------------------------------------------------------------

/// `Firm.first` (`companies(:first_firm)`): the `Firm`-typed row with the lowest key.
async fn first_firm(db: &impl Executor) -> Company {
    Company::query()
        .filter(Company::type_.eq("Firm"))
        .first(db)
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
    let firm = first_firm(&tx).await;
    check("L638", &clients(&firm).count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_counting() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    check("L642", &clients(&firm).count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_counting_with_single_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let n = clients(&firm)
        .filter(Client::name.eq("Microsoft"))
        .count(&tx)
        .await;
    check("L646", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_counting_with_column_name_and_hash() {
    // `count(:name)` counts the non-null names; every client has one.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let n = clients(&firm)
        .filter(Client::name.is_not_null())
        .count(&tx)
        .await;
    check("L650", &n.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_counting_with_association_limit() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `has_many :limited_clients, -> { limit 1 }`: the limit is the association's.
    let firm = k::Firm::find(1, &tx).await.unwrap();
    let limited = || firm.related(k::Firm::limited_clients);
    check("L655", &limited().all(&tx).await.unwrap().len());
    check("L656", &limited().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_finding() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    check("L660", &clients(&firm).all(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_many_with_merged_options() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let limited = || clients(&firm).order_by(Client::id).limit(1);
    check("L668", &limited().count(&tx).await.unwrap());
    check("L669", &limited().all(&tx).await.unwrap().len());
    // `.limit(nil)` drops the association's limit: the relation without one.
    check("L670", &clients(&firm).all(&tx).await.unwrap().len());
}

#[tokio::test]
async fn associations__has_many_associations__test_taking_not_found() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = Author::query()
        .filter(Author::name.eq("Bob"))
        .one(&tx)
        .await
        .unwrap();
    bob.related(Author::posts).delete_all(&tx).await.unwrap();
    check_err("L694", &bob.related(Author::posts).limit(1).one(&tx).await);
    // loaded or not, the finder is the same statement here (R01)
    check_err("L696", &bob.related(Author::posts).limit(1).one(&tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_default_orders() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let c = clients(&firm)
        .order_by(Client::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L740", &c.name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_different_class_name_and_order() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let c = clients(&firm)
        .order_by(Client::id.desc())
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L744", &c.name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let c = firm
        .related(Company::clients_of_firm)
        .order_by(Client::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L748", &c.name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_condition() {
    // `clients_like_ms`: `-> { where("name = 'Microsoft'").order("id") }`, a typed filter.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let q = clients(&firm)
        .filter(Client::name.eq("Microsoft"))
        .order_by(Client::id);
    check("L752", &q.first(&tx).await.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_with_condition_hash() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let q = clients(&firm)
        .filter(Client::name.eq("Microsoft"))
        .order_by(Client::id);
    check("L756", &q.first(&tx).await.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_find_one_message_on_primary_key() {
    // `e.id` / `e.primary_key` / `e.model` are the error's fields, `message` is its text.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    check_err("L805", &clients(&firm).find(0, &tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_find_first() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let by_assoc = clients(&firm)
        .order_by(Client::id)
        .first(&tx)
        .await
        .unwrap();
    check("L883", &by_assoc.as_ref().map(AsRails));
    let by_type = firm
        .related(Company::clients)
        .filter(Client::type_.eq("Client"))
        .order_by(Client::id)
        .first(&tx)
        .await
        .unwrap();
    check("L884", &by_type.as_ref().map(AsRails));
}

#[tokio::test]
async fn associations__has_many_associations__test_find_in_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let c = clients(&firm).find(2, &tx).await.unwrap();
    check("L978", &c.name);
    check_err("L979", &clients(&firm).find(6, &tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_adding_using_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    check("L1037", &clients(&firm).count(&tx).await.unwrap());
    Client::new()
        .firm_id(firm.id)
        .type_("Client")
        .name("Natural Company")
        .create(&tx)
        .await
        .unwrap();
    check("L1039", &clients(&firm).all(&tx).await.unwrap().len());
    check("L1040", &clients(&firm).count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_create_many() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    for name in ["Another Client", "Another Client II"] {
        Client::new()
            .client_of(firm.id)
            .type_("Client")
            .name(name)
            .create(&tx)
            .await
            .unwrap();
    }
    check(
        "L1269",
        &firm
            .related(Company::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    Client::new()
        .client_of(firm.id)
        .type_("Client")
        .name("Another Client")
        .create(&tx)
        .await
        .unwrap();
    let clients = firm
        .related(Company::clients_of_firm)
        .all(&tx)
        .await
        .unwrap();
    check("L1558", &clients.len());
    let clients_of_type = || Company::query().filter(Company::type_.eq("Client"));
    let before = clients_of_type().count(&tx).await.unwrap();
    firm.related(Company::clients_of_firm)
        .delete_all(&tx)
        .await
        .unwrap();
    let after = clients_of_type().count(&tx).await.unwrap();
    check("L1560", &(after - before));
}

#[tokio::test]
async fn associations__has_many_associations__test_included_in_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let q = clients(&firm).filter(Client::id.eq(Id::<Client>::new(2)));
    check("L2029", &q.exists(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let ids = clients(&firm).order_by(Client::id).ids(&tx).await.unwrap();
    check("L2144", &ids.iter().map(|i| *i.get()).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_ordered_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let ids = clients(&firm)
        .order_by(Client::id.desc())
        .ids(&tx)
        .await
        .unwrap();
    check("L2188", &ids.iter().map(|i| *i.get()).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__has_many_associations__test_include_checks_if_record_exists_if_target_not_loaded(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let client = clients(&firm)
        .order_by(Client::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let (found, sql) = capture(clients(&firm).filter(Client::id.eq(client.id)).exists(&tx)).await;
    check("L2274", &sql.statements.len());
    found
        .unwrap()
        .then_some(())
        .expect("the client is in firm.clients");
}

#[tokio::test]
async fn associations__has_many_associations__test_include_returns_false_for_non_matching_record_to_verify_scoping(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let other = Client::new()
        .type_("Client")
        .name("Not Associated")
        .create(&tx)
        .await
        .unwrap();
    let q = clients(&firm).filter(Client::id.eq(other.id));
    check("L2285", &q.exists(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_should_count_instead_of_loading_association(
) {
    // `many?` on an unloaded association is one `count`-style statement (the loaded state
    // asserted on L2383 is a typed fact: nothing is loaded behind the query).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let (_, sql) = capture(clients(&firm).limit(2).count(&tx)).await;
    check("L2380", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_subsequent_calls_to_many_should_use_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let (_, sql) = capture(async {
        clients(&firm).limit(2).count(&tx).await?;
        clients(&firm).limit(2).count(&tx).await
    })
    .await;
    check("L2394", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_should_return_false_if_none_or_one()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let another = Company::find(15, &tx).await.unwrap();
    let ms = || clients(&another).filter(Client::name.eq("Microsoft"));
    check("L2412", &!(ms().count(&tx).await.unwrap() > 1));
    check("L2413", &ms().count(&tx).await.unwrap());
    let firm = Company::find(1, &tx).await.unwrap();
    let limited = || clients(&firm).order_by(Client::id).limit(1);
    check("L2416", &!(limited().count(&tx).await.unwrap() > 1));
    check("L2417", &limited().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_should_return_true_if_more_than_one(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let n = clients(&firm).count(&tx).await.unwrap();
    check("L2422", &(n > 1));
    check("L2423", &n);
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_should_count_instead_of_loading_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let (_, sql) = capture(clients(&firm).exists(&tx)).await;
    check("L2428", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_should_return_true_if_none() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let another = Company::find(15, &tx).await.unwrap();
    let ms = || clients(&another).filter(Client::name.eq("Microsoft"));
    check("L2452", &!ms().exists(&tx).await.unwrap());
    check("L2453", &ms().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_should_return_false_if_any() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(1, &tx).await.unwrap();
    let limited = || firm.related(k::Firm::limited_clients);
    check("L2458", &limited().exists(&tx).await.unwrap());
    check("L2459", &limited().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_count_instead_of_loading_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let (_, sql) = capture(clients(&firm).limit(2).count(&tx)).await;
    check("L2464", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_subsequent_calls_to_one_should_use_query() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let (_, sql) = capture(async {
        clients(&firm).limit(2).count(&tx).await?;
        clients(&firm).limit(2).count(&tx).await
    })
    .await;
    check("L2478", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_return_false_if_zero() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let another = Company::find(15, &tx).await.unwrap();
    let ms = || clients(&another).filter(Client::name.eq("Microsoft"));
    check("L2496", &!(ms().count(&tx).await.unwrap() == 1));
    check("L2497", &ms().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_return_true_if_one() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(1, &tx).await.unwrap();
    let limited = || firm.related(k::Firm::limited_clients);
    check("L2502", &(limited().count(&tx).await.unwrap() == 1));
    check("L2503", &limited().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_should_return_false_if_more_than_one(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = Company::find(1, &tx).await.unwrap();
    let n = clients(&firm).count(&tx).await.unwrap();
    check("L2508", &!(n == 1));
    check("L2509", &n);
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_preloading_with_duplicate_records() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let posts = Post::query()
        .join(Post::comments)
        .with(Post::comments.order_by(Comment::id))
        .order_by(Post::id)
        .all(&tx)
        .await
        .unwrap();
    let ids: Vec<i64> = posts[0].comments().iter().map(|c| *c.id.get()).collect();
    check("L3195", &ids);
}

// ---- known gaps: the port stops on the row of GAPS-PP.md named by the slug ----

#[tokio::test]
async fn associations__has_many_associations__test_should_generate_valid_sql() {
    // Rails L53: raw-sql-fragment
    if gap("raw-sql-fragment") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_custom_primary_key() {
    // Rails L86: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_on_unloaded_association_with_custom_primary_key(
) {
    // Rails L91: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_on_loaded_association_with_custom_primary_key(
) {
    // Rails L96: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_do_not_call_callbacks_for_delete_all() {
    // Rails L314: `delete_all` is one DELETE, so the `before_delete` hook of FunkyBulb never runs.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new().name("honda").create(&tx).await.unwrap();
    FunkyBulb::new()
        .car_id(car.id)
        .name("defaulty")
        .create(&tx)
        .await
        .unwrap();
    let bulbs = || car.related(Car::funky_bulbs);
    check("L317", &bulbs().count(&tx).await.unwrap());
    check("L318", &(bulbs().delete_all(&tx).await.unwrap() as i64));
    check("L319", &bulbs().count(&tx).await.unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_on_association_is_the_same_as_not_loaded(
) {
    // Rails L322: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_on_association_with_nil_dependency_is_the_same_as_not_loaded(
) {
    // Rails L335: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_on_association_clears_scope() {
    // Rails L348: after `delete_all` (nullify) the same relation finds nothing.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let author = Author::new().name("Gannon").create(&tx).await.unwrap();
    Post::new()
        .author_id(author.id)
        .title("test")
        .body("body")
        .create(&tx)
        .await
        .unwrap();
    author
        .related(Author::posts)
        .change()
        .author_id(None)
        .update_all(&tx)
        .await
        .unwrap();
    let first = author.related(Author::posts).first(&tx).await.unwrap();
    check("L353", &first.map(|p| p.id));
}

#[tokio::test]
async fn associations__has_many_associations__test_association_enum_works_properly() {
    // Rails L494: integer-enum
    if gap("integer-enum") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_create_resets_cached_counters() {
    // Rails L603: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_update_all_respects_association_scope() {
    // Rails L621: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_exists_respects_association_scope() {
    // Rails L629: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_find_should_append_to_association_order() {
    // Rails L673: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_taking() {
    // Rails L683: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_using_primary_key() {
    // Rails L759: raw-sql-fragment
    if gap("raw-sql-fragment") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_find_ids() {
    // Rails L782: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_find_all_with_include_and_conditions() {
    // Rails L971: raw-sql-fragment
    if gap("raw-sql-fragment") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_find_grouped() {
    // Rails L982: raw-sql-fragment
    if gap("raw-sql-fragment") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_find_scoped_grouped() {
    // Rails L989: raw-sql-fragment
    if gap("raw-sql-fragment") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_find_scoped_grouped_having() {
    // Rails L996: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_default_select() {
    // Rails L1001: partial-select
    if gap("partial-select") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_select_query_method() {
    // Rails L1005: partial-select
    if gap("partial-select") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_select_without_foreign_key() {
    // Rails L1019: partial-select
    if gap("partial-select") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_create_with_bang_on_has_many_raises_when_record_not_saved(
) {
    // Rails L1063: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_without_counter_cache_option() {
    // Rails L1333: no `counter_cache` option, so `treasures_count` is never maintained. The
    // reflection check (L1338) has no counterpart.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let ship = Ship::new()
        .name("Countless")
        .treasures_count(10)
        .create(&tx)
        .await
        .unwrap();
    let treasures = || ship.related(Ship::treasures);
    check("L1341", &treasures().count(&tx).await.unwrap());
    let before = Ship::find(ship.id, &tx)
        .await
        .unwrap()
        .treasures_count
        .unwrap();
    Treasure::new()
        .ship_id(ship.id)
        .name("Gold")
        .create(&tx)
        .await
        .unwrap();
    let after = Ship::find(ship.id, &tx)
        .await
        .unwrap()
        .treasures_count
        .unwrap();
    check("L1343", &(after - before));
    for t in treasures().all(&tx).await.unwrap() {
        t.delete(&tx).await.unwrap();
    }
    let last = Ship::find(ship.id, &tx)
        .await
        .unwrap()
        .treasures_count
        .unwrap();
    check("L1347", &(last - after));
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_empty_with_counter_cache() {
    // Rails L1475: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_update_on_id_changes_the_counter_cache()
{
    // Rails L1490: moving a reply to another parent moves the counter cache.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = Topic::query()
        .order_by(Topic::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check("L1493", &topic.replies_count.unwrap());
    let first = topic
        .related(Topic::replies)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let first = first.change().parent_id(None).update(&tx).await.unwrap();
    check(
        "L1497",
        &Topic::find(topic.id, &tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
    first
        .change()
        .parent_id(topic.id)
        .update(&tx)
        .await
        .unwrap();
    check(
        "L1500",
        &Topic::find(topic.id, &tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_update_changing_ids_changes_the_counter_cache(
) {
    // Rails L1503: topics 1 and 3, each with replies, trade one reply each.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic1 = Topic::find(1, &tx).await.unwrap();
    let topic2 = Topic::find(3, &tx).await.unwrap();
    let reply1 = topic1
        .related(Topic::replies)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let reply2 = topic2
        .related(Topic::replies)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    reply1
        .change()
        .parent_id(topic2.id)
        .update(&tx)
        .await
        .unwrap();
    check(
        "L1513",
        &Topic::find(topic1.id, &tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
    check(
        "L1514",
        &Topic::find(topic2.id, &tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
    reply2
        .change()
        .parent_id(topic1.id)
        .update(&tx)
        .await
        .unwrap();
    check(
        "L1517",
        &Topic::find(topic1.id, &tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
    check(
        "L1518",
        &Topic::find(topic2.id, &tx)
            .await
            .unwrap()
            .replies_count
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_update_changing_ids_of_inversed_association_changes_the_counter_cache(
) {
    // Rails L1521: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_transaction_when_deleting_persisted() {
    // Rails L1578: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_association_with_primary_key_deletes_correct_records(
) {
    // Rails L1732: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying() {
    // Rails L1804: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying_by_integer_id() {
    // Rails L1817: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying_a_collection() {
    // Rails L1843: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all() {
    // Rails L1859: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all_on_association_clears_scope() {
    // Rails L1873: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all_on_desynced_counter_cache_association(
) {
    // Rails L1881: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_on_association_clears_scope() {
    // Rails L1889: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence() {
    // Rails L1905: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence_for_associations_with_hash_condition()
{
    // `has_many :thinking_posts, -> { where(title: "So I was thinking") }, dependent: :delete_all`:
    // destroying the author deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1, &tx).await.unwrap();
    let before = k::Post::query().count(&tx).await.unwrap();
    david.delete(&tx).await.unwrap();
    let after = k::Post::query().count(&tx).await.unwrap();
    check("L1914", &(after as i64 - before as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_three_levels_of_dependence() {
    // Rails L1929: serialized-attribute
    if gap("serialized-attribute") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence_with_transaction_support_on_failure()
{
    // Rails L1937: singleton-method
    if gap("singleton-method") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence_on_account() {
    // Rails L1948: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_depends_and_nullify() {
    // Rails L1954: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_depends_and_nullify_on_polymorphic_assoc() {
    // Rails L1968: morph-optional
    if gap("morph-optional") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_restrict_with_exception() {
    // Rails L1984: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_included_in_collection_for_composite_keys() {
    // Rails L2032: persistence-composite-key
    if gap("persistence-composite-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_loaded_associations() {
    // Rails L2147: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_counter_cache_on_unloaded_association() {
    // Rails L2163: `size` on an unloaded association is a COUNT.
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new().name("My AppliCar").create(&tx).await.unwrap();
    check(
        "L2165",
        &car.related(Car::engines).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_ignores_include_option() {
    // Rails L2183: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_through() {
    // Rails L2224: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_associations_order_should_be_priority_over_throughs_order(
) {
    // `comments_desc`: `-> { order("comments.id DESC") }` through `posts_sorted_by_id`.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1, &tx).await.unwrap();
    let ids = |rows: Vec<k::Comment>| rows.into_iter().map(|c| *c.id.get()).collect::<Vec<_>>();
    check(
        "L2240",
        &ids(david
            .related(k::Author::comments_desc)
            .all(&tx)
            .await
            .unwrap()),
    );
    let first = david
        .related(k::Author::posts_sorted_by_id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let comments = first
        .related(k::Post::comments)
        .order_by(k::Comment::id)
        .all(&tx)
        .await
        .unwrap();
    check("L2243", &ids(comments));
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_through_respects_hash_conditions() {
    // `hello_posts` (`where "posts.body = 'hello'"`) and `hello_posts_with_hash_conditions`
    // (`where(body: "hello")`) are one typed scope.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = k::Author::find(1, &tx).await.unwrap();
    let mut a = david
        .related(k::Author::hello_posts)
        .all(&tx)
        .await
        .unwrap();
    a.sort_by_key(|p| p.id);
    let mut b = david
        .related(k::Author::hello_posts_with_hash_conditions)
        .all(&tx)
        .await
        .unwrap();
    b.sort_by_key(|p| p.id);
    check("L2252", &a);
    let _ = b;
    // L2253 compares whole `VerySpecialComment` rows (STI `type`, an integer enum `label`):
    // GAPS-PP `sti`, `integer-enum`; only the post half is checked.
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_on_loaded_association_should_not_use_query(
) {
    // Rails L2386: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_on_loaded_association_should_not_use_query(
) {
    // Rails L2434: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_on_loaded_association_should_not_use_query(
) {
    // Rails L2470: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_creating_using_primary_key() {
    // Rails L2542: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_with_polymorphic_has_many_with_custom_columns_name(
) {
    // Rails L2636: morph-custom-columns
    if gap("morph-custom-columns") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_joining_through_a_polymorphic_association_with_a_where_clause(
) {
    // Rails L2646: relation-primary-key
    if gap("relation-primary-key") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_dont_call_save_callbacks_twice_on_has_many() {
    // Rails L2669: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_first_or_create_adds_the_record_to_the_association(
) {
    // Rails L2750: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_first_or_create_adds_the_record_to_the_association_2(
) {
    // Rails L2761: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_does_not_duplicate_associations_when_used_with_natural_primary_keys(
) {
    // Rails L2837: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_association_with_instance_dependent_scope() {
    // `has_many :posts_with_signature, ->(record) { where("posts.title LIKE ?", "%by #{record.name.downcase}%") }`:
    // `scope_with = |q, author| ..` reads the owner (D121).
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let bob = k::Author::find(3, &tx).await.unwrap();
    for title in ["signed post by bob", "anonymous post"] {
        k::Post::new()
            .title(title)
            .body("stuff")
            .author_id(bob.id)
            .create(&tx)
            .await
            .unwrap();
    }
    let mut titles: Vec<String> = bob
        .related(k::Author::posts_with_signature)
        .all(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    titles.sort();
    check("L2926", &titles);
    let david = k::Author::find(1, &tx).await.unwrap();
    let titles: Vec<String> = david
        .related(k::Author::posts_with_signature)
        .all(&tx)
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect();
    check("L2929", &titles);
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_size_on_an_association_that_has_not_been_loaded_performs_a_query(
) {
    // Rails L3059: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_empty_on_an_association_that_has_not_been_loaded_performs_a_query(
) {
    // Rails L3091: collection-proxy
    if gap("collection-proxy") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_with_bang_bubbles_errors_from_associations(
) {
    // Rails L3145: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_create_children_could_be_rolled_back_by_after_save(
) {
    // Rails L3177: association-state
    if gap("association-state") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_with_out_of_range_value() {
    // Rails L3188: assoc-fixture-models
    if gap("assoc-fixture-models") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_association_with_same_foreign_key_name()
{
    // Rails L3198: sti
    if gap("sti") {
        return;
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_reader_on_preloaded_association_with_composite_primary_key(
) {
    // Rails L3265: persistence-composite-key
    if gap("persistence-composite-key") {
        return;
    }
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
    let firm = WFirm::find(1, &tx).await.unwrap();
    let first = firm
        .related(WFirm::clients_of_firm)
        .order_by(WClient::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(WFirm::clients_of_firm)
        .delete(&first, &tx)
        .await
        .unwrap();
    check(
        "L1284",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1285",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_a_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    firm.assoc(WFirm::clients_of_firm)
        .create(WClient::new().name("Another Client"), &tx)
        .await
        .unwrap();
    check(
        "L1545",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    for client in firm.related(WFirm::clients_of_firm).all(&tx).await.unwrap() {
        firm.assoc(WFirm::clients_of_firm)
            .delete(&client, &tx)
            .await
            .unwrap();
    }
    check(
        "L1547",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1548",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_a_item_which_is_not_in_the_collection()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let summit = WClient::query()
        .filter(WClient::name.eq("Summit"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(WFirm::clients_of_firm)
        .delete(&summit, &tx)
        .await
        .unwrap();
    check(
        "L1773",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1774",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    let summit = WClient::find(summit.id, &tx).await.unwrap();
    check("L1775", &summit.client_of.map(|id| *id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_updates_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = Topic::query()
        .order_by(Topic::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1354",
        &topic.related(Topic::replies).count(&tx).await.unwrap(),
    );
    let first = topic
        .related(Topic::replies)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    topic
        .assoc(Topic::replies)
        .delete(&first, &tx)
        .await
        .unwrap();
    let topic = Topic::find(topic.id, &tx).await.unwrap();
    check(
        "L1358",
        &topic.related(Topic::replies).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_an_association_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let client_id = firm
        .related(WFirm::clients_of_firm)
        .order_by(WClient::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap()
        .id;
    check(
        "L1604",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    firm.assoc(WFirm::clients_of_firm).clear(&tx).await.unwrap();
    check(
        "L1608",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1609",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    // Not dependent: the client is still there, with no firm.
    let kept = WClient::find(client_id, &tx).await;
    check(
        "L1613",
        &kept
            .as_ref()
            .map(|c| c.client_of.is_none())
            .unwrap_or(false),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_a_dependent_association_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let rel = || firm.related(WFirm::dependent_clients_of_firm);
    let client_id = rel()
        .order_by(WClient::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap()
        .id;
    check("L1638", &rel().count(&tx).await.unwrap());
    let before = WClient::find(client_id, &tx).await.unwrap();
    check("L1639", &before.client_of.map(|id| *id.get()));
    firm.assoc(WFirm::dependent_clients_of_firm)
        .clear(&tx)
        .await
        .unwrap();
    check("L1644", &rel().count(&tx).await.unwrap());
    check("L1645", &rel().count(&tx).await.unwrap());
    let gone = WClient::query()
        .filter(WClient::id.eq(client_id))
        .first(&tx)
        .await
        .unwrap();
    check("L1649", &gone.map(|c| *c.id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_an_exclusively_dependent_association_collection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let rel = || firm.related(WFirm::exclusively_dependent_clients_of_firm);
    let client_id = rel()
        .order_by(WClient::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap()
        .id;
    check("L1679", &rel().count(&tx).await.unwrap());
    firm.assoc(WFirm::exclusively_dependent_clients_of_firm)
        .clear(&tx)
        .await
        .unwrap();
    check("L1687", &rel().count(&tx).await.unwrap());
    check("L1688", &rel().count(&tx).await.unwrap());
    let gone = WClient::query()
        .filter(WClient::id.eq(client_id))
        .first(&tx)
        .await
        .unwrap();
    check("L1693", &gone.map(|c| *c.id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_without_initial_access() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    firm.assoc(WFirm::clients_of_firm).clear(&tx).await.unwrap();
    check(
        "L1762",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1763",
        &firm
            .related(WFirm::clients_of_firm)
            .count(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_with_option_delete_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let client_id = firm
        .related(WFirm::dependent_clients_of_firm)
        .order_by(WClient::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap()
        .id;
    // `delete_all(:delete_all)`: the rows go in one statement, whatever `dependent:` says.
    let removed = firm
        .assoc(WFirm::dependent_clients_of_firm)
        .clear(&tx)
        .await
        .unwrap();
    check("L1656", &removed);
    let gone = WClient::query()
        .filter(WClient::id.eq(client_id))
        .first(&tx)
        .await
        .unwrap();
    check("L1657", &gone.map(|c| *c.id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_with_option_nullify() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = WFirm::find(1, &tx).await.unwrap();
    let client_id = firm
        .related(WFirm::nullifying_clients_of_firm)
        .order_by(WClient::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap()
        .id;

    let removed = firm
        .assoc(WFirm::nullifying_clients_of_firm)
        .clear(&tx)
        .await
        .unwrap();
    check("L1665", &removed);
    let client = WClient::find(client_id, &tx).await.unwrap();
    check("L1666", &client.client_of.map(|id| *id.get()));
}

// ---- unit C1 (D115): the collection operations -----------------------------------------------
//
// `firm.clients` as a proxy is `firm.assoc(CFirm::clients)`; Rails' loaded target is an explicit
// `Loaded` value (`proxy.load(&db)`, `collection()`, `append`, `reset`, `reload`, `size`). A
// collection never loads itself: `refute_predicate loaded?` on a collection the test never loaded
// is the typed `!collection().is_loaded()`. `<<` is `push` of a stored child; `Client.new(..) <<`
// is a create followed by `push`. `find_each` / `find_in_batches` are `Query` batching in key
// order. Counts of statements are `capture(..)` without the fixture lookups.
use loco_orm_conformance::ar::assoc::c1::*;

#[tokio::test]
async fn associations__has_many_associations__test_find_each() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    check("L837", &!clients.collection().is_loaded());
    let (n, sql) = capture(
        firm.related(CFirm::clients)
            .find_each(1, &tx, async |_| Ok(())),
    )
    .await;
    n.unwrap();
    check("L839", &sql.statements.len());
    check("L843", &!clients.collection().is_loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_each_with_conditions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    let query = firm
        .related(CFirm::clients)
        .filter(CClient::name.eq("Microsoft"));
    let (n, sql) = capture(query.find_each(1, &tx, async |_| Ok(()))).await;
    n.unwrap();
    check("L849", &sql.statements.len());
    check("L856", &!clients.collection().is_loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_in_batches() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    check("L862", &!clients.collection().is_loaded());
    let (n, sql) = capture(
        firm.related(CFirm::clients)
            .find_in_batches(2, &tx, async |_| Ok(())),
    )
    .await;
    n.unwrap();
    check("L864", &sql.statements.len());
    check("L870", &!clients.collection().is_loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_adding() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load(&tx).await.unwrap();
    check("L1026", &loaded.is_loaded());
    let natural = CClient::new()
        .type_("Client")
        .name("Natural Company")
        .create(&tx)
        .await
        .unwrap();
    let natural = clients.push(&natural, &tx).await.unwrap();
    loaded.append(natural);
    check("L1030", &(loaded.size(&tx).await.unwrap() as i64));
    check("L1031", &(loaded.reload(&tx).await.unwrap().len() as i64));
    check("L1032", &loaded.last().map(AsRails));
}

#[tokio::test]
async fn associations__has_many_associations__test_adding_a_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load(&tx).await.unwrap();
    check("L1089", &loaded.is_loaded());
    for name in ["Natural Company", "Apple"] {
        let new = CClient::new()
            .type_("Client")
            .name(name)
            .create(&tx)
            .await
            .unwrap();
        loaded.append(clients.push(&new, &tx).await.unwrap());
    }
    check("L1092", &(loaded.size(&tx).await.unwrap() as i64));
    check("L1093", &(loaded.reload(&tx).await.unwrap().len() as i64));
    let rows: Vec<AsRails<'_, CClient>> = loaded.iter().map(AsRails).collect();
    check("L1094", &relation("Client", &Ok(rows)));
}

#[tokio::test]
async fn associations__has_many_associations__test_create_without_loading_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    check(
        "L1246",
        &(clients.collection().size(&tx).await.unwrap() as i64),
    );
    // Rails' `assert_queries_count(3)` (L1249) counts the savepoint around the create and its
    // own lookups; the typed create is one statement, so that key is not compared.
    clients
        .create(CClient::new().type_("Client").name("Superstars"), &tx)
        .await
        .unwrap();
    check(
        "L1253",
        &(clients.collection().size(&tx).await.unwrap() as i64),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load(&tx).await.unwrap();
    check("L1259", &loaded.is_loaded());
    let made = clients
        .create(CClient::new().type_("Client").name("Another Client"), &tx)
        .await;
    check("L1262", &made.is_ok());
    let made = made.unwrap();
    loaded.append(made);
    check("L1263", &loaded.last().map(AsRails));
    check(
        "L1264",
        &loaded.reload(&tx).await.unwrap().last().map(AsRails),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_with_not_yet_loaded_association_collection(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients_of_firm);
    let mut loaded = clients.load(&tx).await.unwrap();
    check("L1568", &loaded.is_loaded());
    let made = clients
        .create(CClient::new().type_("Client").name("Another Client"), &tx)
        .await
        .unwrap();
    loaded.append(made);
    check("L1571", &(loaded.size(&tx).await.unwrap() as i64));
    loaded.reset();
    clients.clear(&tx).await.unwrap();
    check("L1574", &(loaded.size(&tx).await.unwrap() as i64));
    check("L1575", &(loaded.reload(&tx).await.unwrap().len() as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_unloaded_associations_does_not_load_them(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    check("L2158", &!clients.collection().is_loaded());
    let ids: Vec<i64> = clients
        .ids(&tx)
        .await
        .unwrap()
        .iter()
        .map(|id| *id.get())
        .collect();
    check_unordered("L2159", &ids);
    check("L2160", &!clients.collection().is_loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_include_uses_array_include_after_loaded() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let mut loaded = firm.assoc(CFirm::clients).collection();
    loaded.load(&tx).await.unwrap();
    let client = loaded.first().unwrap().clone();
    let (found, sql) = capture(async { Ok::<_, Error>(loaded.contains(&client)) }).await;
    found.unwrap();
    check("L2262", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_nth_or_last_on_association_should_not_load_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    firm.related(CFirm::clients).first(&tx).await.unwrap();
    firm.related(CFirm::clients).nth(1, &tx).await.unwrap();
    firm.related(CFirm::clients).last(&tx).await.unwrap();
    check("L2293", &!clients.collection().is_loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_or_last_on_loaded_association_should_not_fetch_with_query(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let mut loaded = firm.assoc(CFirm::clients).collection();
    loaded.load(&tx).await.unwrap();
    check("L2299", &loaded.is_loaded());
    let (_, sql) = capture(async {
        Ok::<_, Error>((
            loaded.first().is_some(),
            loaded.as_slice().len(),
            loaded.last().is_some(),
        ))
    })
    .await;
    check("L2301", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_nth_or_last_on_existing_record_with_create_should_not_load_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    clients
        .create(CClient::new().type_("Client").name("Foo"), &tx)
        .await
        .unwrap();
    check("L2344", &!clients.collection().is_loaded());
    let (_, sql) = capture(async {
        firm.related(CFirm::clients).first(&tx).await?;
        firm.related(CFirm::clients).nth(1, &tx).await?;
        firm.related(CFirm::clients).last(&tx).await
    })
    .await;
    check("L2346", &sql.statements.len());
    check("L2352", &!clients.collection().is_loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_first_or_last_with_integer_on_association_should_not_load_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::find(1, &tx).await.unwrap();
    let clients = firm.assoc(CFirm::clients);
    clients
        .create(CClient::new().type_("Client").name("Foo"), &tx)
        .await
        .unwrap();
    check("L2368", &!clients.collection().is_loaded());
    let (_, sql) = capture(async {
        firm.related(CFirm::clients).first_n(2, &tx).await?;
        firm.related(CFirm::clients).last_n(2, &tx).await
    })
    .await;
    check("L2370", &sql.statements.len());
    check("L2375", &!clients.collection().is_loaded());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_size_on_an_association_that_has_been_loaded_does_not_perform_query(
) {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new().create(&tx).await.unwrap();
    FunkyBulb::new().car_id(car.id).create(&tx).await.unwrap();
    let car_two = Car::new().create(&tx).await.unwrap();
    let one = car.assoc(Car::funky_bulbs).load(&tx).await.unwrap();
    let none = car_two.assoc(Car::funky_bulbs).load(&tx).await.unwrap();
    let (n, sql) = capture(one.size(&tx)).await;
    check("L3082", &sql.statements.len());
    n.unwrap();
    let (n, sql) = capture(none.size(&tx)).await;
    check("L3086", &sql.statements.len());
    n.unwrap();
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_empty_on_an_association_that_has_been_loaded_does_not_performs_query(
) {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let car = Car::new().create(&tx).await.unwrap();
    FunkyBulb::new().car_id(car.id).create(&tx).await.unwrap();
    let car_two = Car::new().create(&tx).await.unwrap();
    let one = car.assoc(Car::funky_bulbs).load(&tx).await.unwrap();
    let none = car_two.assoc(Car::funky_bulbs).load(&tx).await.unwrap();
    let (_, sql) = capture(async { Ok::<_, Error>(one.is_empty()) }).await;
    check("L3114", &sql.statements.len());
    let (_, sql) = capture(async { Ok::<_, Error>(none.is_empty()) }).await;
    check("L3118", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_less() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::query()
        .filter(CFirm::type_.eq("Firm"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    let first_client = CClient::find(2, &tx).await.unwrap();
    let replaced = clients.replace(&[first_client], &tx).await;
    check("L2074", &replaced.is_ok());
    let mut loaded = clients.collection();
    check("L2076", &(loaded.reload(&tx).await.unwrap().len() as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_new() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::query()
        .filter(CFirm::type_.eq("Firm"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    let second_client = CClient::find(3, &tx).await.unwrap();
    // `Client.new("name" => "New Client")` is stored first: a replace takes stored rows.
    let new_client = CClient::new()
        .type_("Client")
        .name("New Client")
        .create(&tx)
        .await
        .unwrap();
    clients
        .replace(&[second_client, new_client], &tx)
        .await
        .unwrap();
    let mut loaded = clients.collection();
    check("L2090", &(loaded.reload(&tx).await.unwrap().len() as i64));
    // Rails asks `include?(:first_client)`, a symbol that is never a record: the client that
    // the replace took out of the collection stands for it.
    let first_client = CClient::find(2, &tx).await.unwrap();
    check(
        "L2091",
        &clients.contains(&first_client, &tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_assign_ids_ignoring_blanks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::new()
        .type_("Firm")
        .name("Apple")
        .create(&tx)
        .await
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    // `[id, nil, id, ""]`: blanks have no typed spelling; the ids are the two real ones.
    clients
        .set_ids([Id::new(2), Id::new(3)], &tx)
        .await
        .unwrap();
    let mut loaded = clients.collection();
    check("L2220", &(loaded.reload(&tx).await.unwrap().len() as i64));
    let second_client = CClient::find(3, &tx).await.unwrap();
    check(
        "L2221",
        &clients.contains(&second_client, &tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_update_all_on_association_accessed_before_save()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::new()
        .type_("Firm")
        .name("Firm")
        .create(&tx)
        .await
        .unwrap();
    let clients = firm.assoc(CFirm::clients);
    let first = CClient::query()
        .filter(CClient::type_.eq("Client"))
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    clients.push(&first, &tx).await.unwrap();
    let updated = firm
        .related(CFirm::clients)
        .change()
        .description("Great!")
        .update_all(&tx)
        .await
        .unwrap();
    check("L767", &(updated as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_reload_with_query_cache() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let cache = Cached::new(&tx);
    // Populate the cache with a query, then with a second one (`firm.clients.load`).
    let firm = first_firm(&cache).await;
    let _ = clients(&firm).all(&cache).await;
    check("L939", &i64::try_from(cache.len()).unwrap_or(-1));
    // `reload` empties the cache and reads again; the next `load` is the cached read.
    cache.clear();
    let (_, sql) = capture(clients(&firm).all(&cache)).await;
    check("L942", &sql.statements.len());
    let (_, sql) = capture(clients(&firm).all(&cache)).await;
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
        .type_("Firm")
        .name("firm name")
        .create(&cache)
        .await
        .unwrap();
    let client = Client::new()
        .firm_id(firm.id)
        .type_("Client")
        .name("client name")
        .create(&cache)
        .await
        .unwrap();
    let _ = clients(&firm).all(&cache).await;
    cache
        .uncached(async |c| client.change().name("new client name").update(c).await)
        .await
        .unwrap();
    let firm = Company::query().find(firm.id, &cache).await.unwrap();
    // `reload`: the cache is emptied first.
    cache.clear();
    let names = clients(&firm)
        .all(&cache)
        .await
        .map(|v| v.into_iter().map(|c| c.name).collect::<Vec<_>>());
    check("L966", &names);
}
use loco_orm_conformance::ar::assoc::k1 as k;

#[tokio::test]
async fn associations__has_many_associations__test_dependent_association_respects_optional_conditions_on_delete(
) {
    // `dependent: :delete_all` on a scoped association deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(9, &tx).await.unwrap();
    for name in ["BigShot Inc.", "SmallTime Inc."] {
        k::Client::new()
            .type_("Client")
            .name(name)
            .client_of(firm.id)
            .create(&tx)
            .await
            .unwrap();
    }
    let firm_id = firm.id;
    let others = || k::Client::query().filter(k::Client::client_of.eq(firm_id));
    check("L1701", &others().count(&tx).await);
    check(
        "L1702",
        &firm
            .related(k::Firm::dependent_conditional_clients_of_firm)
            .count(&tx)
            .await,
    );
    firm.delete(&tx).await.unwrap();
    check("L1705", &others().count(&tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_dependent_association_respects_optional_sanitized_conditions_on_delete(
) {
    // `dependent: :delete_all` on a scoped association deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(9, &tx).await.unwrap();
    for name in ["BigShot Inc.", "SmallTime Inc."] {
        k::Client::new()
            .type_("Client")
            .name(name)
            .client_of(firm.id)
            .create(&tx)
            .await
            .unwrap();
    }
    let firm_id = firm.id;
    let others = || k::Client::query().filter(k::Client::client_of.eq(firm_id));
    check("L1713", &others().count(&tx).await);
    check(
        "L1714",
        &firm
            .related(k::Firm::dependent_sanitized_conditional_clients_of_firm)
            .count(&tx)
            .await,
    );
    firm.delete(&tx).await.unwrap();
    check("L1717", &others().count(&tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_dependent_association_respects_optional_hash_conditions_on_delete(
) {
    // `dependent: :delete_all` on a scoped association deletes only the rows the scope reaches.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = k::Firm::find(9, &tx).await.unwrap();
    for name in ["BigShot Inc.", "SmallTime Inc."] {
        k::Client::new()
            .type_("Client")
            .name(name)
            .client_of(firm.id)
            .create(&tx)
            .await
            .unwrap();
    }
    let firm_id = firm.id;
    let others = || k::Client::query().filter(k::Client::client_of.eq(firm_id));
    check("L1725", &others().count(&tx).await);
    check(
        "L1726",
        &firm
            .related(k::Firm::dependent_hash_conditional_clients_of_firm)
            .count(&tx)
            .await,
    );
    firm.delete(&tx).await.unwrap();
    check("L1729", &others().count(&tx).await);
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
    let firm = CFirm::find(1, &tx).await.unwrap();
    let ids = |v: Vec<Id<CClient>>| v.iter().map(|i| *i.get()).collect::<Vec<i64>>();
    check(
        "L2177",
        &ids(firm.assoc(CFirm::clients).ids(&tx).await.unwrap()),
    );
    let client = firm
        .related(CFirm::clients)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(CFirm::clients)
        .delete(&client, &tx)
        .await
        .unwrap();
    check(
        "L2180",
        &ids(firm.assoc(CFirm::clients).ids(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_dependent_when_deleted_from_association()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = C2Firm::query()
        .filter(C2Firm::type_.eq("Firm"))
        .order_by(C2Firm::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    check(
        "L1919",
        &firm.related(C2Firm::clients).count(&tx).await.unwrap(),
    );
    let client = firm
        .related(C2Firm::clients)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(C2Firm::clients)
        .delete(&client, &tx)
        .await
        .unwrap();
    check_err("L1924", &C2Client::find(*client.id.get(), &tx).await);
    check_err(
        "L1925",
        &firm.related(C2Firm::clients).find(client.id, &tx).await,
    );
    check(
        "L1926",
        &firm.related(C2Firm::clients).count(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_deleting_by_integer_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = HDeveloper::find(1, &tx).await.unwrap();
    let project = HProject::find(1, &tx).await.unwrap();
    // `assert_difference "david.projects.count", -1` records no value; the size below does.
    david
        .assoc(HDeveloper::projects)
        .delete(&project, &tx)
        .await
        .unwrap();
    check(
        "L1785",
        &david
            .related(HDeveloper::projects)
            .count(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_same_content() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = CFirm::query()
        .filter(CFirm::type_.eq("Firm"))
        .order_by(CFirm::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    firm.assoc(CFirm::clients).replace(&[], &tx).await.unwrap();
    // `assert_no_queries { firm.clients = [] }` needs a loaded target; a collection here
    // is read each time, so only the collection read back afterwards is asserted.
    firm.assoc(CFirm::clients).replace(&[], &tx).await.unwrap();
    let out = firm.related(CFirm::clients).all(&tx).await.unwrap();
    check("L2119", &out);
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new().name("Gannon").create(&tx).await.unwrap();
    let post = author
        .assoc(Author::posts)
        .create(Post::new().title("test").body("body"), &tx)
        .await
        .unwrap();
    author
        .assoc(Author::posts)
        .delete(&post, &tx)
        .await
        .unwrap();
    let first = author.related(Author::posts).first(&tx).await.unwrap();
    check("L1902", &first.map(|p| *p.id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_update_all_on_association_accessed_before_save_with_explicit_foreign_key(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = C2Client::query()
        .filter(C2Client::type_.eq("Client"))
        .order_by(C2Client::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let firm = C2Firm::new()
        .id(Id::new(100))
        .name("Firm")
        .create(&tx)
        .await
        .unwrap();
    firm.assoc(C2Firm::clients).push(&first, &tx).await.unwrap();
    let updated = firm
        .related(C2Firm::clients)
        .change()
        .description("Great!")
        .update_all(&tx)
        .await
        .unwrap();
    check("L774", &(updated as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_association_protect_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let invoice = C2Invoice::new().id(Id::new(1)).create(&tx).await.unwrap();
    let items = invoice.assoc(C2Invoice::line_items);
    let key = |item: &C2LineItem| item.invoice_id.map(|i| *i.get());
    let wrong = Some(Id::<C2Invoice>::new(*invoice.id.get() + 1));
    // `new` / `build` are typed drafts: the draft is written to read its key back.
    check(
        "L464",
        &key(&items.build(C2LineItem::new()).create(&tx).await.unwrap()),
    );
    check(
        "L467",
        &key(&items
            .build(C2LineItem::new().invoice_id(wrong))
            .create(&tx)
            .await
            .unwrap()),
    );
    check(
        "L470",
        &key(&items.build(C2LineItem::new()).create(&tx).await.unwrap()),
    );
    check(
        "L473",
        &key(&items
            .build(C2LineItem::new().invoice_id(wrong))
            .create(&tx)
            .await
            .unwrap()),
    );
    check(
        "L476",
        &key(&items.create(C2LineItem::new(), &tx).await.unwrap()),
    );
    check(
        "L479",
        &key(&items
            .create(C2LineItem::new().invoice_id(wrong), &tx)
            .await
            .unwrap()),
    );
}

async fn replies_count(topic: &CTopic, tx: &impl Executor) -> i64 {
    i64::from(topic.reload(tx).await.unwrap().replies_count.unwrap_or(0))
}

#[tokio::test]
async fn associations__has_many_associations__test_pushing_association_updates_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = CTopic::query()
        .order_by(CTopic::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let reply = CReply::new().create(&tx).await.unwrap();
    let before = replies_count(&topic, &tx).await;
    topic
        .assoc(CTopic::replies)
        .push(&reply, &tx)
        .await
        .unwrap();
    check("L1444", &(replies_count(&topic, &tx).await - before));
}

#[tokio::test]
async fn associations__has_many_associations__test_clearing_updates_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = CTopic::query()
        .order_by(CTopic::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    let before = replies_count(&topic, &tx).await;
    topic.assoc(CTopic::replies).clear(&tx).await.unwrap();
    check("L1621", &(replies_count(&topic, &tx).await - before));
}

#[tokio::test]
async fn associations__has_many_associations__test_custom_named_counter_cache() {
    let cx = Cx::new(FIXTURES_F2).await;
    let tx = cx.tx().await;
    let topic = CTopic::find(1, &tx).await.unwrap();
    let before = replies_count(&topic, &tx).await;
    topic
        .assoc(CTopic::approved_replies)
        .clear(&tx)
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
        .order_by(Car::id)
        .first(&tx)
        .await
        .unwrap()
        .unwrap();
    car.assoc(Car::engines)
        .create(Engine::new().id(Id::new(5000)), &tx)
        .await
        .unwrap();
    let before = i64::from(car.reload(&tx).await.unwrap().engines_count.unwrap_or(0));
    car.assoc(Car::engines).clear(&tx).await.unwrap();
    check(
        "L1630",
        &(i64::from(car.reload(&tx).await.unwrap().engines_count.unwrap_or(0)) - before),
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
        let tag = Tag::query().first(&tx).await.unwrap().unwrap();
        let len = Post::query()
            .join(Post::taggings)
            .filter(Tagging::tag_id.eq(tag.id))
            .limit(10)
            .count(&tx)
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
            .title("fooo")
            .body("baa")
            .create(&tx)
            .await
            .unwrap();
        Tagging::new()
            .taggable(TaggingTaggable::SubStiPost(post.id))
            .create(&tx)
            .await
            .unwrap();
        let rows = post.related(SubStiPost::taggings).all(&tx).await;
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
            .name("Some Company")
            .create(&tx)
            .await
            .unwrap();
        NamespacedClient::new()
            .name("Some Client")
            .firm_id(firm.id)
            .create(&tx)
            .await
            .unwrap();
        let stats = NamespacedFirm::query()
            .join_as::<ClientsCompanies, _, _>(
                NamespacedFirm::id.eq(ClientsCompanies::col(NamespacedClient::firm_id)),
            )
            .filter(ClientsCompanies::col(NamespacedClient::type_).eq(WhichNamespaced::Client))
            .filter(NamespacedFirm::id.eq(firm.id))
            .group_by(NamespacedFirm::id)
            .select((
                NamespacedFirm::id,
                count_of(ClientsCompanies::col(NamespacedClient::id)),
            ))
            .all(&tx)
            .await
            .unwrap();
        check("L2524", &stats.first().map(|row| row.1));
    }
}
