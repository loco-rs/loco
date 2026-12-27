//! `insert_all_test.rb`, the bulk writes through a collection that holds unsaved records (XL, D3117): Rails' `author.books.build`
//! leaves a new record in the target, `author.books.insert_all(..)` keeps it and reports a deprecation, and the target is
//! reset otherwise.
#![allow(non_snake_case)]

use loco_orm::error::{BulkMethod, Deprecation};
use loco_orm_conformance::ar::assoc::bk::{BkAuditLog, BkDeveloper};
use loco_orm_conformance::ar::assoc::i3::{AuthorI3, BookI3};
use loco_orm_conformance::oracle::check_held;
use loco_orm_conformance::prelude::*;

/// Only `books`, as in Rails' file: the new author's id is 1, the `author_id` of the fixture books, so `author.books` holds
/// them too.
const FIXTURES: &[&str] = &["books"];

/// `author = Author.create!(name: "Rafael"); author.books.build(title: "Unpersisted Book")`.
macro_rules! with_unpersisted {
    ($tx:expr) => {{
        let author = AuthorI3::new()
            .set(AuthorI3::name, "Rafael")
            .create()
            .on($tx)
            .await
            .unwrap();
        let mut books = author.assoc(AuthorI3::books).collection();
        books.build(BookI3::new().set(BookI3::name, "Unpersisted Book"));
        books
    }};
}

/// `author.books.load; author.books.pluck(:title)`: the rows read and the unsaved records still in the target, sorted.
macro_rules! titles {
    ($books:expr, $tx:expr) => {{
        let mut names: Vec<String> = $books
            .load()
            .on($tx)
            .await
            .unwrap()
            .iter()
            .filter_map(|b| b.name.clone())
            .collect();
        names.extend($books.built().iter().filter_map(|b| b.get(BookI3::name)));
        names.sort();
        names
    }};
}

#[allow(
    clippy::ref_option,
    reason = "callers hold the recorded Option and borrow it whole"
)]
fn deprecated(found: &Option<Deprecation>, wanted: BulkMethod) -> bool {
    matches!(
        found,
        Some(Deprecation::BulkWriteWithUnpersisted { method, unpersisted: 1, .. }) if *method == wanted
    )
}

#[tokio::test]
async fn insert_all__test_insert_all_with_unpersisted_records_triggers_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut books = with_unpersisted!(&tx);
    let write = books
        .insert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict_ignore();
    let written = books.write(write, &tx).await.unwrap();
    check_held(
        "L958",
        &["assert"],
        deprecated(&written.deprecation, BulkMethod::InsertAll),
    );
    check("L963", &titles!(books, &tx));
}

#[tokio::test]
async fn insert_all__test_insert_with_unpersisted_records_triggers_deprecation() {
    // `books.insert(..)`: a collection has the bulk form only, which Rails' `insert` calls with a list of
    // one. The deprecation names that form.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut books = with_unpersisted!(&tx);
    let write = books
        .insert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict_ignore();
    let written = books.write(write, &tx).await.unwrap();
    check_held(
        "L982",
        &["assert"],
        deprecated(&written.deprecation, BulkMethod::InsertAll),
    );
    check("L987", &titles!(books, &tx));
}

#[tokio::test]
async fn insert_all__test_insert_all_bang_with_unpersisted_record_triggers_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut books = with_unpersisted!(&tx);
    let write = books.insert_all([BookI3::new().set(BookI3::name, "New Book")]);
    let written = books.write(write, &tx).await.unwrap();
    check_held(
        "L1004",
        &["assert"],
        deprecated(&written.deprecation, BulkMethod::InsertAllBang),
    );
    check("L1009", &titles!(books, &tx));
}

#[tokio::test]
async fn insert_all__test_upsert_all_with_unpersisted_record_triggers_deprecation() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut books = with_unpersisted!(&tx);
    let write = books
        .upsert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict(BookI3::id)
        .update_all_columns();
    let written = books.write(write, &tx).await.unwrap();
    check_held(
        "L1026",
        &["assert"],
        deprecated(&written.deprecation, BulkMethod::UpsertAll),
    );
    check("L1031", &titles!(books, &tx));
}

#[tokio::test]
async fn insert_all__test_upsert_with_unpersisted_record_triggers_deprecation() {
    // `books.upsert(..)`: a collection has the bulk form only, which Rails' `upsert` calls with a list of
    // one. The deprecation names that form.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut books = with_unpersisted!(&tx);
    let write = books
        .upsert_all([BookI3::new().set(BookI3::name, "New Book")])
        .on_conflict(BookI3::id)
        .update_all_columns();
    let written = books.write(write, &tx).await.unwrap();
    check_held(
        "L1050",
        &["assert"],
        deprecated(&written.deprecation, BulkMethod::UpsertAll),
    );
    check("L1055", &titles!(books, &tx));
}

// ---- `insert_all` resets a loaded association -----------------------------------------------------------------------

#[tokio::test]
async fn insert_all__test_insert_all_resets_relation() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let developer = BkDeveloper::new()
        .set(BkDeveloper::name, "Alyssa")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut logs = developer.assoc(BkDeveloper::audit_logs).collection();
    logs.load().on(&tx).await.unwrap();
    let from = logs.loaded();
    let write = logs.insert_all([BkAuditLog::new().set(BkAuditLog::message, "event")]);
    logs.write(write, &tx).await.unwrap();
    check(
        "L807",
        &serde_json::json!({ "from": from, "to": logs.loaded() }),
    );
}

#[tokio::test]
async fn insert_all__test_upsert_all_resets_relation() {
    let cx = Cx::new(&["developers"]).await;
    let tx = cx.tx().await;
    let developer = BkDeveloper::new()
        .set(BkDeveloper::name, "Alyssa")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let mut logs = developer.assoc(BkDeveloper::audit_logs).collection();
    // The developer's own audit log is the row the upsert meets.
    let stored = logs.load().on(&tx).await.unwrap()[0].id;
    let from = logs.loaded();
    let write = logs
        .upsert_all([BkAuditLog::new()
            .set(BkAuditLog::id, stored)
            .set(BkAuditLog::message, "event")])
        .on_conflict(BkAuditLog::id)
        .update_all_columns();
    logs.write(write, &tx).await.unwrap();
    check(
        "L849",
        &serde_json::json!({ "from": from, "to": logs.loaded() }),
    );
}
