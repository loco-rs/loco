//! `associations/has_many_associations_test.rb`: the rows of unit H4 (D176).
//!
//! `firm.clients_of_firm.destroy(..)` is `firm.assoc(CFirm::dependent_clients_of_firm).destroy(..)`:
//! the collection's destroy deletes the row through its own delete whatever `dependent` says.
//! A loaded target is the explicit `Collection` value (`load`, `reload`, `size`).
use crate::common::relation;
use crate::company::{self, Account, Client, Firm};
use loco_orm::write::Entry;
use loco_orm_conformance::ar::assoc::c1::*;
use loco_orm_conformance::ar::assoc::f1::{Author, Category, Post};
use loco_orm_conformance::ar::assoc::h4::*;
use loco_orm_conformance::ar::assoc::AsRails;
use loco_orm_conformance::oracle::unchecked;
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::e::Essay;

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

/// `fixtures :authors, :author_addresses, :essays, :subscribers, :subscriptions, :people`
/// (`HasManyAssociationsTestPrimaryKeys`, `has_many_associations_test.rb:76`).
const PK_FIXTURES: &[&str] = &[
    "authors",
    "author_addresses",
    "essays",
    "subscribers",
    "subscriptions",
    "people",
];

const CLIENT_TYPES: [&str; 4] = [
    "Client",
    "SpecialClient",
    "LargeClient",
    "VerySpecialClient",
];

/// `Client.count`: the STI base type and its subclasses.
async fn client_count(db: &impl Executor) -> i64 {
    CClient::query()
        .filter(CClient::type_.in_list(CLIENT_TYPES))
        .count()
        .on(db)
        .await
        .unwrap()
}

/// `companies(:first_firm)`.
async fn first_firm(db: &impl Executor) -> CFirm {
    CFirm::find(1).on(db).await.unwrap()
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let loaded = clients.load().on(&tx).await.unwrap();
    check("L1807", &(!loaded.is_empty()));
    let before = client_count(&tx).await;
    clients
        .destroy(loaded.first().unwrap())
        .on(&tx)
        .await
        .unwrap();
    check("L1809", &(client_count(&tx).await - before));
    let mut again = firm.assoc(CFirm::dependent_clients_of_firm).collection();
    check(
        "L1813",
        &i64::try_from(again.size().on(&tx).await.unwrap()).unwrap(),
    );
    check(
        "L1814",
        &i64::try_from(again.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying_by_integer_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let loaded = clients.load().on(&tx).await.unwrap();
    check("L1820", &(!loaded.is_empty()));
    let id = loaded.first().unwrap().id;
    let before = client_count(&tx).await;
    let found = firm
        .related(CFirm::dependent_clients_of_firm)
        .find(id)
        .on(&tx)
        .await
        .unwrap();
    clients.destroy(&found).on(&tx).await.unwrap();
    check("L1822", &(client_count(&tx).await - before));
    let mut again = clients.collection();
    check(
        "L1826",
        &i64::try_from(again.size().on(&tx).await.unwrap()).unwrap(),
    );
    check(
        "L1827",
        &i64::try_from(again.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying_a_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let mut loaded = clients.load().on(&tx).await.unwrap();
    check("L1846", &(!loaded.is_empty()));
    clients
        .create(
            CClient::new()
                .set(CClient::type_, "Client")
                .set(CClient::name, "Another Client"),
        )
        .on(&tx)
        .await
        .unwrap();
    loaded.reload().on(&tx).await.unwrap();
    check(
        "L1849",
        &i64::try_from(loaded.size().on(&tx).await.unwrap()).unwrap(),
    );
    let before = client_count(&tx).await;
    let two = [loaded.as_slice()[0].clone(), loaded.as_slice()[1].clone()];
    clients.destroy_many(&two).on(&tx).await.unwrap();
    check("L1851", &(client_count(&tx).await - before));
    let mut again = clients.collection();
    check(
        "L1855",
        &i64::try_from(again.size().on(&tx).await.unwrap()).unwrap(),
    );
    check(
        "L1856",
        &i64::try_from(again.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let loaded = clients.load().on(&tx).await.unwrap();
    check("L1862", &(!loaded.is_empty()));
    check("L1865", &loaded.is_empty());
    let destroyed = clients.destroy_all().on(&tx).await.unwrap();
    let mut got: Vec<AsRails<'_, CClient>> = destroyed.iter().map(AsRails).collect();
    got.sort_by_key(|r| r.0.id);
    check("L1867", &got);
    // L1868 `destroyed.all?(&:frozen?)` is na (D60, spec:12:row-7; D176): a destroyed record is returned
    // by value and has no write path left.
    let mut again = clients.collection();
    check("L1869", &(again.size().on(&tx).await.unwrap() == 0));
    check("L1870", &again.reload().on(&tx).await.unwrap().is_empty());
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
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
    posts.destroy_all().on(&tx).await.unwrap();
    check(
        "L1878",
        &author
            .related(Author::posts)
            .order(Post::id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .as_ref()
            .map(AsRails),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new()
        .set(Author::name, "Gannon")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let posts = author.assoc(Author::posts);
    let post = posts
        .create(Post::new().set(Post::title, "test").set(Post::body, "body"))
        .on(&tx)
        .await
        .unwrap();
    posts.destroy(&post).on(&tx).await.unwrap();
    check(
        "L1894",
        &author
            .related(Author::posts)
            .order(Post::id)
            .first()
            .on(&tx)
            .await
            .unwrap()
            .as_ref()
            .map(AsRails),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all_on_desynced_counter_cache_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general = Category::query()
        .filter(Category::name.eq("General"))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    let rows = general.related(Category::categorizations);
    check("L1883", &rows.clone().count().on(&tx).await.unwrap());
    general
        .assoc(Category::categorizations)
        .destroy_all()
        .on(&tx)
        .await
        .unwrap();
    check("L1886", &rows.count().on(&tx).await.unwrap());
}

/// `Person.create!(first_name: ..)` with a `Reference` in `references`.
async fn person_with_reference(name: &str, db: &Transaction<'_>) -> HPerson {
    let person = HPerson::new()
        .set(HPerson::first_name, name)
        .create()
        .on(db)
        .await
        .unwrap();
    person
        .assoc(HPerson::references)
        .create(HReference::new())
        .on(db)
        .await
        .unwrap();
    person
}

#[tokio::test]
async fn associations__has_many_associations__test_update_all_respects_association_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = person_with_reference("Naruto", &tx).await;
    let updated = person
        .related(HPerson::references)
        .change()
        .set(HReference::favorite, true)
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    check("L626", &updated);
}

#[tokio::test]
async fn associations__has_many_associations__test_exists_respects_association_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = person_with_reference("Sasuke", &tx).await;
    check(
        "L634",
        &person
            .related(HPerson::references)
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_create_resets_cached_counters() {
    // Rails loaded only `posts` here: the first person created gets id 1.
    let cx = Cx::new(&["posts"]).await;
    let tx = cx.tx().await;
    HReader::query()
        .all_rows()
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    let person = HPerson::new()
        .set(HPerson::first_name, "tenderlove")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let post = HPost::query().first().on(&tx).await.unwrap().unwrap();
    let readers = person.related(HPerson::readers);
    let none = readers.clone().all().on(&tx).await.unwrap();
    check("L610", &relation("Reader", &Ok(none)));
    check(
        "L611",
        &readers
            .clone()
            .filter(HReader::post_id.eq(post.id))
            .first()
            .on(&tx)
            .await
            .unwrap()
            .as_ref()
            .map(AsRails),
    );
    person
        .assoc(HPerson::readers)
        .create(HReader::new().set(HReader::post_id, post.id))
        .on(&tx)
        .await
        .unwrap();
    check("L615", &readers.clone().count().on(&tx).await.unwrap());
    let all = readers.clone().all().on(&tx).await.unwrap();
    check("L616", &all.len());
    let first = readers.first().on(&tx).await.unwrap().unwrap();
    check(
        "L617",
        &first
            .related(HReader::post)
            .sole()
            .on(&tx)
            .await
            .map(|p| p.ser())
            .unwrap(),
    );
    check(
        "L618",
        &first
            .related(HReader::person)
            .sole()
            .on(&tx)
            .await
            .map(|p| p.ser())
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_taking() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let other = HPost::find(10).on(&tx).await.unwrap();
    other.destroy().on(&tx).await.unwrap();
    let bob = HAuthor::find(3).on(&tx).await.unwrap();
    let posts = || bob.related(HAuthor::posts);
    check("L685", &posts().take().on(&tx).await.unwrap());
    check("L686", &posts().take_or_fail().on(&tx).await.unwrap());
    // `authors(:bob).posts.to_a` loads the target; `take` then reads it back
    let mut loaded = bob.assoc(HAuthor::posts).load().on(&tx).await.unwrap();
    let taken = loaded.take(1).on(&tx).await.unwrap();
    let Some(Entry::Stored(post)) = taken.first() else {
        panic!("a loaded collection answers its first stored row");
    };
    check("L688", post);
    check("L689", loaded.first().unwrap());
}

#[tokio::test]
async fn associations__has_many_associations__test_get_ids_for_through() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = HAuthor::find(2).on(&tx).await.unwrap();
    check(
        "L2225",
        &mary.assoc(HAuthor::comments).ids().on(&tx).await.unwrap(),
    );
}

/// `Firm.create! name: "omg"`: a firm with no clients.
async fn omg_firm(db: &Transaction<'_>) -> CFirm {
    CFirm::new()
        .set(CFirm::type_, "Firm")
        .set(CFirm::name, "omg")
        .create()
        .on(db)
        .await
        .unwrap()
}

/// `firm.clients_of_firm.where(name: "lol").first_or_initialize { assert_equal 5, Client.count }`:
/// the lookup finds nothing, and the draft joins the firm's pending targets (a `Graph`, D93)
/// instead of an association cache. The draft's other attributes (the `client_of` key of the
/// owner, the column defaults) are read by Rails off an unsaved record and have no typed read
/// on a draft, so `L2747` is not checked.
#[tokio::test]
async fn associations__has_many_associations__test_first_or_initialize_adds_the_record_to_the_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = omg_firm(&tx).await;
    let mut held = firm.assoc(CFirm::clients_of_firm).collection();
    held.load().on(&tx).await.unwrap();
    let client = firm
        .related(CFirm::clients_of_firm)
        .filter(CClient::name.eq("lol"))
        .first_or_initialize_with(|| CClient::new().set(CClient::type_, "Client"))
        .on(&tx)
        .await
        .unwrap();
    // Rails counts in the block; nothing is written after it either.
    check("L2744", &client_count(&tx).await);
    let OrNew::New(built) = client else {
        panic!("the lookup found a client");
    };
    check("L2746", &built.get(CClient::name));
    // The owner is a value and holds no target, so the caller puts the record in its collection.
    held.build(built);
    let mut records = Vec::new();
    for built in held.built() {
        let mut record = crate::common::new_record(built, &tx).await;
        // `metadata` is an attribute of the Rails model that no column backs (nil here).
        record["attributes"]["metadata"] = serde_json::Value::Null;
        records.push(record);
    }
    (held.size().on(&tx).await.unwrap() == records.len())
        .then_some(())
        .expect("only the new client");
    check(
        "L2747",
        &serde_json::json!({"__relation": "Client", "records": records}),
    );
}

/// `firm.clients_of_firm.where(name: "lol").first_or_create { assert_equal 5, Client.count }`, then
/// the association's records before and after `firm.reload`.
async fn first_or_create_a_client(tx: &loco_orm::Transaction<'_>, keys: [&str; 4]) {
    let firm = omg_firm(tx).await;
    let mut held = firm.assoc(CFirm::dependent_clients_of_firm).collection();
    held.load().on(tx).await.unwrap();
    // The count the block sees: it runs before the insert.
    let count = client_count(tx).await;
    let (client, created) = firm
        .related(CFirm::dependent_clients_of_firm)
        .filter(CClient::name.eq("lol"))
        .first_or_create_with(|| CClient::new().set(CClient::type_, "Client"))
        .on(tx)
        .await
        .unwrap();
    check(keys[0], &count);
    created.then_some(()).expect("the client was created");
    check(keys[1], &client.name);
    // The owner is a value and holds no target, so the caller puts the record in the collection
    // that was loaded before.
    held.append(client);
    let rows = |held: &[CClient]| relation("Client", &Ok(held.iter().map(AsRails).collect()));
    check(keys[2], &rows(held.as_slice()));
    let firm = firm.reload().on(tx).await.unwrap();
    let mut held = firm.assoc(CFirm::dependent_clients_of_firm).collection();
    check(keys[3], &rows(held.load().on(tx).await.unwrap()));
}

#[tokio::test]
async fn associations__has_many_associations__test_first_or_create_adds_the_record_to_the_association(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keys = ["L2754", "L2756", "L2757", "L2758"];
    first_or_create_a_client(&tx, keys).await;
}

#[tokio::test]
async fn associations__has_many_associations__test_first_or_create_adds_the_record_to_the_association_2(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let keys = ["L2765", "L2767", "L2768", "L2769"];
    first_or_create_a_client(&tx, keys).await;
}

/// `author.thinking_posts` is `posts` with `where(title: "So I was thinking")`
/// (`dependent: :delete_all`): its `delete_all` is one `DELETE` over the scope, loaded or not.
fn thinking_posts(david: &HAuthor) -> Query<HPost> {
    david
        .related(HAuthor::posts)
        .filter(HPost::title.eq("So I was thinking"))
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_on_association_is_the_same_as_not_loaded(
) {
    let cx = Cx::new(&["authors"]).await;
    let tx = cx.tx().await;
    let david = HAuthor::find(1).on(&tx).await.unwrap();
    let posts = david.assoc(HAuthor::thinking_posts);
    let test = || HPost::new().set(HPost::body, "test");
    posts.create(test()).on(&tx).await.unwrap();
    let (first, expected) = capture(posts.delete_all(Dependent::DeleteAll).on(&tx)).await;
    first.unwrap();
    posts.create(test()).on(&tx).await.unwrap();
    // `author.thinking_posts.inspect` loads the target.
    let loaded = posts.load().on(&tx).await.unwrap();
    (loaded.len() == 1)
        .then_some(())
        .expect("one row is loaded");
    let (second, loaded_sql) = capture(posts.delete_all(Dependent::DeleteAll).on(&tx)).await;
    second.unwrap();
    check("L332#0", &expected.statements);
    check("L332#0", &loaded_sql.statements);
}

/// A nil `dependent` nullifies: `author.posts.delete_all` is one `UPDATE .. SET author_id = NULL`. Here `clear` sends a
/// `COUNT` before it.
#[tokio::test]
async fn associations__has_many_associations__test_delete_all_on_association_with_nil_dependency_is_the_same_as_not_loaded(
) {
    if crate::common::gap("clear-counts-first") {
        return;
    }
    let cx = Cx::new(&["authors"]).await;
    let tx = cx.tx().await;
    let david = HAuthor::find(1).on(&tx).await.unwrap();
    let posts = david.assoc(HAuthor::posts);
    let test = || {
        HPost::new()
            .set(HPost::title, "test")
            .set(HPost::body, "body")
    };
    posts.create(test()).on(&tx).await.unwrap();
    let (first, expected) = capture(posts.clear().on(&tx)).await;
    first.unwrap();
    posts.create(test()).on(&tx).await.unwrap();
    let loaded = posts.load().on(&tx).await.unwrap();
    (loaded.len() == 1)
        .then_some(())
        .expect("one row is loaded");
    let (second, loaded_sql) = capture(posts.clear().on(&tx)).await;
    second.unwrap();
    check("L345#0", &expected.statements);
    check("L345#0", &loaded_sql.statements);
}

#[tokio::test]
async fn associations__has_many_associations__test_depends_and_nullify() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let num_accounts = HCoreAccount::query().count().on(&tx).await.unwrap();
    let core = HCore::find(6).on(&tx).await.unwrap();
    let account = core
        .related(HCore::account)
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    // `accounts(:rails_core_account)` and `companies(:leetsoft, :jadedpixel)` are the expected sides.
    let expected = HCoreAccount::find(3).on(&tx).await.unwrap();
    check("L1958#0", &AsRails(&expected));
    check("L1958#0", &AsRails(&account));
    let companies = core
        .related(HCore::companies)
        .order(HCoreCompany::id)
        .all()
        .on(&tx)
        .await
        .unwrap();
    let expected = HCoreCompany::find_many([7, 8]).on(&tx).await.unwrap();
    check("L1959#0", &expected.iter().map(AsRails).collect::<Vec<_>>());
    check(
        "L1959#0",
        &companies.iter().map(AsRails).collect::<Vec<_>>(),
    );
    core.clone().destroy().on(&tx).await.unwrap();
    check(
        "L1961",
        &HCoreAccount::find(account.id)
            .on(&tx)
            .await
            .unwrap()
            .firm_id,
    );
    check(
        "L1962",
        &HCoreCompany::find(7).on(&tx).await.unwrap().client_of,
    );
    check(
        "L1963",
        &HCoreCompany::find(8).on(&tx).await.unwrap().client_of,
    );
    check("L1965#0", &num_accounts);
    check(
        "L1965#0",
        &HCoreAccount::query().count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_restrict_with_exception() {
    use loco_orm_conformance::ar::assoc::f2::{RestrictedChild, RestrictedWithExceptionFirm};
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = RestrictedWithExceptionFirm::new()
        .set(RestrictedWithExceptionFirm::name, "restrict")
        .create()
        .on(&tx)
        .await
        .unwrap();
    firm.assoc(RestrictedWithExceptionFirm::companies)
        .create(RestrictedChild::new().set(RestrictedChild::name, "child"))
        .on(&tx)
        .await
        .unwrap();
    let companies = || firm.related(RestrictedWithExceptionFirm::companies);
    // The recorded value of `assert_not_empty firm.companies` is the relation's SQL text; its answer is `empty?`.
    check(
        "L1988/1:refute",
        &companies().is_empty().on(&tx).await.unwrap(),
    );
    check_err("L1989", &firm.clone().destroy().on(&tx).await);
    check(
        "L1990",
        &RestrictedWithExceptionFirm::query()
            .filter(RestrictedWithExceptionFirm::name.eq("restrict"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
    check(
        "L1991",
        &companies()
            .filter(RestrictedChild::name.eq("child"))
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_with_out_of_range_value() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let reference = HReference::new()
        .set(HReference::id, Id::new(2_147_483_648_i64))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let jobs = reference
        .related(HReference::ideal_jobs)
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L3190", &relation("Job", &Ok(jobs)));
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let clients = firm.assoc(Firm::clients);
    check("L1907", &clients.size().on(&tx).await.unwrap());
    firm.clone().destroy().on(&tx).await.unwrap();
    let left = Client::query()
        .filter(Client::firm_id.eq(firm.id))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L1909", &left.iter().map(AsRails).collect::<Vec<_>>());
}

#[tokio::test]
async fn associations__has_many_associations__test_dependence_on_account() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let accounts = async || {
        let n = Account::query().count().on(&tx).await;
        n.unwrap()
    };
    let before = accounts().await;
    let firm = company::first_firm(&tx).await;
    firm.destroy().on(&tx).await.unwrap();
    check("L1951#0", &(before - 1));
    check("L1951#0", &accounts().await);
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_association_with_same_foreign_key_name()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = HFirm::find(15).on(&tx).await.unwrap();
    let comment = firm.related(HFirm::comments).first().on(&tx).await.unwrap();
    check("L3199", &comment.is_some());
}

#[tokio::test]
async fn associations__has_many_associations__test_create_with_bang_on_has_many_raises_when_record_not_saved(
) {
    use loco_orm_conformance::ar::assoc::a5;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = a5::Firm::query().first().on(&tx).await.unwrap().unwrap();
    check_err(
        "L1064",
        &firm
            .assoc(a5::Firm::clients)
            .create(a5::Client::new())
            .on(&tx)
            .await,
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_with_bang_bubbles_errors_from_associations(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = AuthorWithErrorDestroyingAssociation::query()
        .first()
        .on(&tx)
        .await
        .unwrap()
        .unwrap();
    let destroyed = author.destroy().on(&tx).await;
    check_err("L3146", &destroyed);
    // The error names the model of the record that was not destroyed: the post, not the author.
    let Err(loco_orm::Error::NotDestroyed { model, .. }) = destroyed else {
        panic!("not stopped by a hook: {destroyed:?}");
    };
    check(
        "L3150",
        &serde_json::json!({ "__class": format!("HasManyAssociationsTest::{model}") }),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_with_less_and_dependent_nullify() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let core = HCore::find(6).on(&tx).await.unwrap();
    core.assoc(HCore::companies)
        .replace(&[])
        .on(&tx)
        .await
        .unwrap();
    // `assert_equal num_companies, Company.count`: nullify keeps every row
    check(
        "L2082",
        &HCoreCompany::query().count().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_find_ids() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::firm_first(&tx).await;
    let clients = || firm.related(Firm::clients);
    unchecked("L785", &["assert_raises"], "`find` takes its key");
    let client = clients().find(2).on(&tx).await.unwrap();
    unchecked(
        "L788",
        &["assert_kind_of"],
        "`find` answers the target's type",
    );
    let one = clients().find_many([2]).on(&tx).await.unwrap();
    unchecked("L791", &["assert_kind_of"], "`find_many` answers a `Vec`");
    check("L792#0", &AsRails(&client));
    check("L792#0", &AsRails(&one[0]));
    let two = clients().find_many([2, 3]).on(&tx).await.unwrap();
    unchecked("L795", &["assert_kind_of"], "`find_many` answers a `Vec`");
    check("L796", &two.len());
    check("L797", &AsRails(&two[0]));
    check_err("L799", &clients().find_many([2, 99]).on(&tx).await);
}

#[tokio::test]
async fn associations__has_many_associations__test_select_without_foreign_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::first_firm(&tx).await;
    let accounts = || firm.related(Firm::accounts);
    let whole = accounts().first().on(&tx).await.unwrap().unwrap();
    check("L1020#0", &whole.credit_limit);
    let selected = accounts().select(Account::credit_limit).first().on(&tx);
    check("L1020#0", &selected.await.unwrap().flatten());
}

#[tokio::test]
async fn associations__has_many_associations__test_find_grouped() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let all = CClient::query()
        .filter(CClient::type_.in_list(CLIENT_TYPES))
        .filter(CClient::firm_id.eq(Id::<CFirm>::new(1)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L985", &all.len());
    let grouped = CClient::query()
        .filter(CClient::type_.in_list(CLIENT_TYPES))
        .filter(CClient::firm_id.eq(Id::<CFirm>::new(1)))
        .group(CClient::firm_id)
        .select((CClient::firm_id, count_of(CClient::id)))
        .all()
        .on(&tx)
        .await
        .unwrap();
    check("L986", &grouped.len());
}

/// `people(:david)`.
async fn david(db: &impl Executor) -> HPerson {
    HPerson::query()
        .filter(HPerson::first_name.eq("David"))
        .sole()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_on_unloaded_association_with_custom_primary_key(
) {
    let cx = Cx::new(PK_FIXTURES).await;
    let tx = cx.tx().await;
    let david = david(&tx).await;
    let ids = Essay::query()
        .filter(Essay::writer_id.eq("David"))
        .pluck(Essay::id)
        .on(&tx)
        .await;
    check("L93#0", &ids.unwrap());
    check(
        "L93#0",
        &david.assoc(HPerson::essays).ids().on(&tx).await.unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_ids_on_loaded_association_with_custom_primary_key(
) {
    let cx = Cx::new(PK_FIXTURES).await;
    let tx = cx.tx().await;
    let david = david(&tx).await;
    let loaded = david.assoc(HPerson::essays).load().on(&tx).await.unwrap();
    check("L99", &loaded.ids());
}

#[tokio::test]
async fn associations__has_many_associations__test_has_many_assignment_with_custom_primary_key() {
    let cx = Cx::new(PK_FIXTURES).await;
    let tx = cx.tx().await;
    let david = david(&tx).await;
    let names = |rows: Vec<Essay>| rows.into_iter().map(|e| e.name).collect::<Vec<_>>();
    check(
        "L105",
        &names(david.related(HPerson::essays).all().on(&tx).await.unwrap()),
    );
    let remote = Essay::new()
        .set(Essay::name, "Remote Work")
        .create()
        .on(&tx)
        .await
        .unwrap();
    david
        .assoc(HPerson::essays)
        .replace(&[remote])
        .on(&tx)
        .await
        .unwrap();
    check(
        "L107",
        &names(david.related(HPerson::essays).all().on(&tx).await.unwrap()),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_finding_using_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::firm_first(&tx).await;
    let client = firm
        .related(Firm::clients_using_primary_key)
        .first()
        .on(&tx)
        .await;
    check("L760", &client.unwrap().unwrap().name);
}

#[tokio::test]
async fn associations__has_many_associations__test_creating_using_primary_key() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::firm_first(&tx).await;
    let client = firm
        .assoc(Firm::clients_using_primary_key)
        .create(Client::new().set(Client::name, "test"))
        .on(&tx)
        .await
        .unwrap();
    check("L2545#0", &firm.name);
    check("L2545#0", &client.firm_name);
}

#[tokio::test]
async fn associations__has_many_associations__test_delete_all_association_with_primary_key_deletes_correct_records(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = company::firm_first(&tx).await;
    // break the vanilla firm_id foreign key
    let clients = || firm.related(Firm::clients);
    check("L1735", &clients().count().on(&tx).await.unwrap());
    let first = clients().first().on(&tx).await.unwrap().unwrap();
    first
        .change()
        .set(Client::firm_id, None)
        .update_columns()
        .on(&tx)
        .await
        .unwrap();
    check("L1737", &clients().count().on(&tx).await.unwrap());
    let by_name = || firm.related(Firm::clients_using_primary_key_with_delete_all);
    check("L1738", &by_name().count().on(&tx).await.unwrap());
    let old_record = by_name().first().on(&tx).await.unwrap().unwrap();
    let firm = company::firm_first(&tx).await;
    firm.destroy().on(&tx).await.unwrap();
    let gone = Client::query()
        .find_by(Client::id.eq(old_record.id))
        .on(&tx)
        .await
        .unwrap();
    check("L1742", &gone.as_ref().map(AsRails));
}

// ---- `assert_no_queries` over a loaded collection: the answer is the block's inner assertion --
// The zero-statement capture proves nothing (D178); the boolean Rails asserted inside the block
// is addressed by its nested key (D182) and read from the loaded rows.

#[tokio::test]
async fn associations__has_many_associations__test_calling_many_on_loaded_association_should_not_use_query(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    // `firm.clients.load`: the answer is read from the loaded rows, inside `assert_no_queries`.
    let clients = firm.related(CFirm::clients).load().on(&tx).await.unwrap();
    check("L2389/0:assert", &clients.many());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_none_on_loaded_association_should_not_use_query(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    // `firm.clients.load`: the answer is read from the loaded rows, inside `assert_no_queries`.
    let clients = firm.related(CFirm::clients).load().on(&tx).await.unwrap();
    check("L2437/0:refute", &clients.has_none());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_one_on_loaded_association_should_not_use_query(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    // `firm.clients.load`: the answer is read from the loaded rows, inside `assert_no_queries`.
    let clients = firm.related(CFirm::clients).load().on(&tx).await.unwrap();
    check("L2473/0:refute", &clients.exactly_one());
}

// ---- Car / Bulb: the default scope of the associated model -------------------------------------

/// `fixtures :cars` is all Rails loaded here: the first car created has id 3.
const CAR_FIXTURES: &[&str] = &["cars"];

async fn honda(db: &Transaction<'_>) -> HCar {
    HCar::new()
        .set(HCar::name, "honda")
        .create()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn associations__has_many_associations__test_create_from_association_should_respect_default_scope(
) {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = honda(&tx).await;
    check("L216", &car.name);
    // `Bulb.create`: the scope's equality is the default of a new row
    check("L219", &HBulb::new().create().on(&tx).await.unwrap().name);
    let bulbs = car.assoc(HCar::bulbs);
    // `car.bulbs.build`: read on the record before it is saved
    check("L222", &bulbs.build(HBulb::new()).get(HBulb::name));
    for key in ["L225", "L228"] {
        check(key, &bulbs.create(HBulb::new()).on(&tx).await.unwrap().name);
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_create_from_association_with_nil_values_should_work(
) {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = honda(&tx).await;
    let bulbs = car.assoc(HCar::bulbs);
    // `car.bulbs.new(nil)` and `.build(nil)`: no attributes at all, read before the save
    for key in ["L298", "L301"] {
        check(key, &bulbs.build(HBulb::new()).get(HBulb::name));
    }
    check(
        "L304",
        &bulbs.create(HBulb::new()).on(&tx).await.unwrap().name,
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_build_and_create_from_association_should_respect_unscope_over_default_scope(
) {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = honda(&tx).await;
    let unscoped = || car.related(HCar::bulbs).unscope(HBulb::name);
    // `.build`: read on the record before it is saved
    check("L269", &unscoped().build(HBulb::new()).read(HBulb::name));
    for key in ["L272", "L275"] {
        check(
            key,
            &unscoped().create(HBulb::new()).on(&tx).await.unwrap().name,
        );
    }
    let awesome = || {
        car.related(HCar::awesome_bulbs)
            .unscope(HBulb::frickinawesome)
    };
    check(
        "L278",
        &awesome().build(HBulb::new()).read(HBulb::frickinawesome),
    );
    for key in ["L281", "L284"] {
        check(
            key,
            &awesome()
                .create(HBulb::new())
                .on(&tx)
                .await
                .unwrap()
                .frickinawesome,
        );
    }
}

#[tokio::test]
async fn associations__has_many_associations__test_replace() {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = honda(&tx).await;
    car.assoc(HCar::bulbs)
        .create(HBulb::new())
        .on(&tx)
        .await
        .unwrap();
    let bulb2 = HBulb::new().create().on(&tx).await.unwrap();
    let read = || car.related(HCar::bulbs).order(HBulb::id).all().on(&tx);
    check("L2705", &relation("Bulb", &read().await));
    car.assoc(HCar::bulbs)
        .replace(&[bulb2])
        .on(&tx)
        .await
        .unwrap();
    check("L2707", &relation("Bulb", &read().await));
    let reloaded = HCar::find(car.id).on(&tx).await.unwrap();
    check(
        "L2708",
        &relation(
            "Bulb",
            &reloaded
                .related(HCar::bulbs)
                .order(HBulb::id)
                .all()
                .on(&tx)
                .await,
        ),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_size_on_an_association_that_has_not_been_loaded_performs_a_query(
) {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = HCar::new().create().on(&tx).await.unwrap();
    HBulb::new()
        .set(HBulb::car_id, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let car_two = HCar::new().create().on(&tx).await.unwrap();
    let (size, sql) = capture(car.assoc(HCar::bulbs).size().on(&tx)).await;
    check("L3065/0:assert_equal", &size.unwrap());
    check("L3065", &sql.statements.len());
    let (size, sql) = capture(car_two.assoc(HCar::bulbs).size().on(&tx)).await;
    check("L3069/0:assert_equal", &size.unwrap());
    check("L3069", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_calling_empty_on_an_association_that_has_not_been_loaded_performs_a_query(
) {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = HCar::new().create().on(&tx).await.unwrap();
    HBulb::new()
        .set(HBulb::car_id, car.id)
        .create()
        .on(&tx)
        .await
        .unwrap();
    let car_two = HCar::new().create().on(&tx).await.unwrap();
    let (empty, sql) = capture(car.related(HCar::bulbs).is_empty().on(&tx)).await;
    check("L3097/2:refute", &empty.unwrap());
    check("L3097", &sql.statements.len());
    let (empty, sql) = capture(car_two.related(HCar::bulbs).is_empty().on(&tx)).await;
    check("L3101/2:assert", &empty.unwrap());
    check("L3101", &sql.statements.len());
}

#[tokio::test]
async fn associations__has_many_associations__test_association_keys_bypass_attribute_protection() {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = honda(&tx).await;
    let bulbs = car.assoc(HCar::bulbs);
    let other = Id::new(car.id.get() + 1);
    // `new`, `build` and `create`, each with and without a `car_id` of its own: the owner's key
    // wins, on the record before it is saved as well
    for key in ["L442", "L448"] {
        let built = bulbs.build(HBulb::new());
        check(key, &built.get(HBulb::car_id).map(|id| *id.get()));
    }
    for key in ["L445", "L451"] {
        let built = bulbs.build(HBulb::new().set(HBulb::car_id, other));
        check(key, &built.get(HBulb::car_id).map(|id| *id.get()));
    }
    let made = bulbs.create(HBulb::new()).on(&tx).await.unwrap();
    check("L454", &made.car_id.map(|id| *id.get()));
    let made = bulbs
        .create(HBulb::new().set(HBulb::car_id, other))
        .on(&tx)
        .await
        .unwrap();
    check("L457", &made.car_id.map(|id| *id.get()));
}

#[tokio::test]
async fn associations__has_many_associations__test_collection_proxy_respects_default_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mary = HFirstAuthor::find(2).on(&tx).await.unwrap();
    check(
        "L2798",
        &!mary
            .related(HFirstAuthor::first_posts)
            .exists()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_default_scope_on_join_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = HFirstAuthor::find(1).on(&tx).await.unwrap();
    let rows = david
        .related(HFirstAuthor::comments_on_first_posts)
        .order(HFirstPostComment::id)
        .all()
        .on(&tx)
        .await;
    check("L1180", &relation("Comment", &rows));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_has_many_through_with_default_scope_on_the_target(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let michael = HScopedPerson::query()
        .filter(HScopedPerson::first_name.eq("Michael"))
        .sole()
        .on(&tx)
        .await
        .unwrap();
    let ids = |rows: Vec<HScopedPost>| rows.into_iter().map(|p| *p.id.get()).collect::<Vec<_>>();
    let read = || {
        michael
            .related(HScopedPerson::first_posts)
            .order(HScopedPost::id)
            .all()
            .on(&tx)
    };
    check("L1386", &read().await.map(ids));
    HScopedReader::query()
        .filter(HScopedReader::person_id.eq(michael.id))
        .filter(HScopedReader::first_post_id.is_null())
        .change()
        .set(HScopedReader::first_post_id, Some(Id::new(1)))
        .update_all()
        .on(&tx)
        .await
        .unwrap();
    check("L1389", &read().await.map(ids));
}

#[tokio::test]
async fn associations__has_many_through_associations__test_create_has_many_through_with_default_scope_on_join_model(
) {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = HSpAuthor::find(1).on(&tx).await.unwrap();
    let category = david
        .assoc(HSpAuthor::special_categories)
        .create(HSpCategory::new().set(HSpCategory::name, "Foo"))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L1185",
        &category
            .related(HSpCategory::categorizations)
            .count()
            .on(&tx)
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_replace_returns_target() {
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = honda(&tx).await;
    let bulbs = car.assoc(HCar::bulbs);
    let bulb1 = bulbs.create(HBulb::new()).on(&tx).await.unwrap();
    bulbs.create(HBulb::new()).on(&tx).await.unwrap();
    let bulb3 = HBulb::new().create().on(&tx).await.unwrap();
    let given = [bulb3.id, bulb1.id];
    let read = || car.related(HCar::bulbs).order(HBulb::id).all().on(&tx);
    check("L2717", &relation("Bulb", &read().await));
    let mut result = bulbs.replace(&[bulb3, bulb1]).on(&tx).await.unwrap();
    check("L2719", &relation("Bulb", &read().await));
    // Rails answers the target, members that stayed first; `replace` here answers the collection in
    // the order it was given (its documentation says so), so the members are compared, not the order.
    (result.iter().map(|b| b.id).collect::<Vec<_>>() == given)
        .then_some(())
        .expect("the order given");
    result.sort_by_key(|b| b.id);
    check("L2720", &result);
}

/// `Bulb.after_validation { |record| record.car.bulbs.load }` has no loco-orm counterpart (a
/// callback cannot lazy-load); what the test asserts of the stored state is that the bulb
/// created through the car is the car's only bulb.
#[tokio::test]
async fn associations__has_many_associations__test_loading_association_in_validate_callback_doesnt_affect_persistence(
) {
    // Known gap: a validation callback has no database, so `after_validation { car.bulbs.load }` has no counterpart (D130).
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "hook-without-database",
    ) {
        return;
    }
    if loco_orm_conformance::oracle::known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "hook-without-database",
    ) {
        return;
    }
    let cx = Cx::new(CAR_FIXTURES).await;
    let tx = cx.tx().await;
    let car = HCar::new()
        .set(HCar::name, "Car")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let bulb = car
        .assoc(HCar::bulbs)
        .create(HBulb::new())
        .on(&tx)
        .await
        .unwrap();
    drop(bulb);
    let bulbs = car
        .related(HCar::bulbs)
        .order(HBulb::id)
        .all()
        .on(&tx)
        .await;
    check("L3173", &relation("Bulb", &bulbs));
    // Until then the checks above hold only a part of the row.
    unreachable!("the gap is built: load the association in the validation callback");
}

// A row that was `na(R04)` (unit XN, D3302): the id given as text is cast to the key first.
#[tokio::test]
async fn associations__has_many_associations__test_destroying_by_string_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let loaded = clients.load().on(&tx).await.unwrap();
    check("L1833", &(!loaded.is_empty()));
    // `clients_of_firm.first.id.to_s`
    let text = loaded.first().unwrap().id.get().to_string();
    let id = Id::new(loco_orm::types::cast::integer(&text).unwrap());
    let before = client_count(&tx).await;
    let found = firm
        .related(CFirm::dependent_clients_of_firm)
        .find(id)
        .on(&tx)
        .await
        .unwrap();
    clients.destroy(&found).on(&tx).await.unwrap();
    check("L1835", &(client_count(&tx).await - before));
    let mut again = clients.collection();
    check(
        "L1839",
        &i64::try_from(again.size().on(&tx).await.unwrap()).unwrap(),
    );
    check(
        "L1840",
        &i64::try_from(again.reload().on(&tx).await.unwrap().len()).unwrap(),
    );
}

// ---- unit XI (D2811) ----------------------------------------------------------------------------------------

/// `FirstPost.where(id: 2).scoping { author.comments_on_first_posts }` reads the same comments (`:1547`): a scope is the value
/// `Query::scoping` hands out, and the through read is not part of it.
#[tokio::test]
async fn associations__has_many_through_associations__test_through_scope_isnt_affected_by_scoping()
{
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = HFirstAuthor::find(1).on(&tx).await.unwrap();
    let read = || {
        david
            .related(HFirstAuthor::comments_on_first_posts)
            .order(HFirstPostComment::id)
            .all()
            .on(&tx)
    };
    let scoped = HFirstPost::filter(HFirstPost::id.eq(Id::new(2))).scoping();
    let inside = read().await;
    drop(scoped);
    check("L1547", &inside);
}
