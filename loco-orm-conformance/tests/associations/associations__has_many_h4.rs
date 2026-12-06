//! `associations/has_many_associations_test.rb`: the rows of unit H4 (D176).
//!
//! `firm.clients_of_firm.destroy(..)` is `firm.assoc(CFirm::dependent_clients_of_firm).destroy(..)`:
//! the collection's destroy deletes the row through its own delete whatever `dependent` says.
//! A loaded target is the explicit `Collection` value (`load`, `reload`, `size`).
use loco_orm_conformance::ar::assoc::c1::*;
use loco_orm_conformance::ar::assoc::AsRails;
use loco_orm_conformance::ar::assoc::f1::{Author, Categorization, Category, Post};
use loco_orm_conformance::prelude::*;

/// `fixtures :accounts, :companies, :categories, :posts, :categorizations, :comments, :tags,
/// :taggings, :author_addresses, :authors, :owners, :pets, :developers, :projects,
/// :developers_projects, :people, :readers, :references, :jobs` (`has_many_associations_test.rb:39`).
const FIXTURES: &[&str] = &[
    "accounts", "companies", "categories", "posts", "categorizations", "comments", "tags",
    "taggings", "author_addresses", "authors", "developers", "projects", "developers_projects",
    "people", "readers", "references", "jobs",
];

const CLIENT_TYPES: [&str; 4] = ["Client", "SpecialClient", "LargeClient", "VerySpecialClient"];

/// `Client.count`: the STI base type and its subclasses.
async fn client_count(db: &impl Executor) -> i64 {
    CClient::query()
        .filter(CClient::type_.in_list(CLIENT_TYPES))
        .count(db)
        .await
        .unwrap()
}

/// `companies(:first_firm)`.
async fn first_firm(db: &impl Executor) -> CFirm {
    CFirm::find(1, db).await.unwrap()
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let loaded = clients.load(&tx).await.unwrap();
    check("L1807", &loaded.is_loaded());
    let before = client_count(&tx).await;
    clients.destroy(loaded.first().unwrap(), &tx).await.unwrap();
    // `assert_difference "Client.count", -1` records no value: the difference is asserted here.
    assert_eq!(client_count(&tx).await - before, -1);
    let mut again = firm.assoc(CFirm::dependent_clients_of_firm).collection();
    check("L1813", &(again.size(&tx).await.unwrap() as i64));
    check("L1814", &(again.reload(&tx).await.unwrap().len() as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying_by_integer_id() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let loaded = clients.load(&tx).await.unwrap();
    check("L1820", &loaded.is_loaded());
    let id = loaded.first().unwrap().id;
    let before = client_count(&tx).await;
    let found = firm
        .related(CFirm::dependent_clients_of_firm)
        .find(id, &tx)
        .await
        .unwrap();
    clients.destroy(&found, &tx).await.unwrap();
    assert_eq!(client_count(&tx).await - before, -1);
    let mut again = clients.collection();
    check("L1826", &(again.size(&tx).await.unwrap() as i64));
    check("L1827", &(again.reload(&tx).await.unwrap().len() as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_destroying_a_collection() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let mut loaded = clients.load(&tx).await.unwrap();
    check("L1846", &loaded.is_loaded());
    clients
        .create(CClient::new().type_("Client").name("Another Client"), &tx)
        .await
        .unwrap();
    loaded.reload(&tx).await.unwrap();
    check("L1849", &(loaded.size(&tx).await.unwrap() as i64));
    let before = client_count(&tx).await;
    let two = [loaded.as_slice()[0].clone(), loaded.as_slice()[1].clone()];
    clients.destroy_many(&two, &tx).await.unwrap();
    assert_eq!(client_count(&tx).await - before, -2);
    let mut again = clients.collection();
    check("L1855", &(again.size(&tx).await.unwrap() as i64));
    check("L1856", &(again.reload(&tx).await.unwrap().len() as i64));
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let firm = first_firm(&tx).await;
    let clients = firm.assoc(CFirm::dependent_clients_of_firm);
    let loaded = clients.load(&tx).await.unwrap();
    check("L1862", &loaded.is_loaded());
    check("L1865", &loaded.is_empty());
    let destroyed = clients.destroy_all(&tx).await.unwrap();
    let mut got: Vec<AsRails<'_, CClient>> = destroyed.iter().map(AsRails).collect();
    got.sort_by_key(|r| r.0.id);
    check("L1867", &got);
    let mut again = clients.collection();
    check("L1869", &(again.size(&tx).await.unwrap() == 0));
    check("L1870", &again.reload(&tx).await.unwrap().is_empty());
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new().name("Gannon").create(&tx).await.unwrap();
    let posts = author.assoc(Author::posts);
    posts
        .create(Post::new().title("test").body("body"), &tx)
        .await
        .unwrap();
    posts.destroy_all(&tx).await.unwrap();
    check(
        "L1878",
        &author.related(Author::posts).first(&tx).await.unwrap().as_ref().map(AsRails),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_on_association_clears_scope() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let author = Author::new().name("Gannon").create(&tx).await.unwrap();
    let posts = author.assoc(Author::posts);
    let post = posts
        .create(Post::new().title("test").body("body"), &tx)
        .await
        .unwrap();
    posts.destroy(&post, &tx).await.unwrap();
    check(
        "L1894",
        &author.related(Author::posts).first(&tx).await.unwrap().as_ref().map(AsRails),
    );
}

#[tokio::test]
async fn associations__has_many_associations__test_destroy_all_on_desynced_counter_cache_association() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let general = Category::query()
        .filter(Category::name.eq("General"))
        .one(&tx)
        .await
        .unwrap();
    let rows = general.related(Category::categorizations);
    check("L1883", &rows.clone().count(&tx).await.unwrap());
    general
        .assoc(Category::categorizations)
        .destroy_all(&tx)
        .await
        .unwrap();
    check("L1886", &rows.count(&tx).await.unwrap());
    let _ = Categorization::query();
}
