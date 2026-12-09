//! `bind_parameter_test.rb` (unit Z1, D131): the rows that observe statements and their binds.
//!
//! The `sql.active_record` subscriber (`LogListener`) is `Db::on_statement`: its
//! [`StatementEvent`] carries the SQL and the typed bound values, so `payload[:binds]`
//! is `event.binds()`. Rails' `QueryAttribute` is an opaque Ruby object in the trace.
//!
//! Not ported, with the reason (D131):
//! - `test_logs_binds_after_type_cast`, `test_logs_unnamed_binds`,
//!   `test_binds_with_filtered_attributes` assert the text of Rails' `LogSubscriber`
//!   line and `filter_attributes`; loco-orm has no log formatter (R14), the binds are
//!   typed values on the event instead.
//! - `test_bind_params_to_sql_with_unprepared_statements` and
//!   `test_nested_unprepared_statements`: `unprepared_statement` switches the adapter to
//!   inline literals; loco-orm always sends bound parameters (R17).

use std::sync::{Arc, Mutex};

use loco_orm::Value;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::{Author, Topic};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value as Json};

const FIXTURES: &[&str] = &["topics", "authors", "author_addresses", "posts"];

/// A recorded `{"__opaque": class}`.
struct Opaque(&'static str);

impl Ser for Opaque {
    fn ser(&self) -> Json {
        json!({ "__opaque": self.0 })
    }
}

type Seen = Arc<Mutex<Vec<(String, Vec<Value>)>>>;

/// `ActiveSupport::Notifications.subscribe("sql.active_record", LogListener.new)`.
fn listen(cx: &Cx) -> Seen {
    let seen = Seen::default();
    let sink = Arc::clone(&seen);
    cx.db().on_statement(move |e| {
        sink.lock()
            .unwrap()
            .push((e.sql().to_owned(), e.binds().to_vec()));
    });
    seen
}

#[tokio::test]
async fn bind_parameter__test_binds_are_logged() {
    // `exec_query("select * from topics where id = ?", "SQL", [QueryAttribute("id", 1)])`, then
    // `assert_equal binds, message[:binds]`: the oracle keeps each bind as `[name, value]`; the
    // event's binds are the typed values, in order, and the bind's name is the column it feeds.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let seen = listen(&cx);
    let marker = match cx.dialect() {
        Dialect::Sqlite => "?",
        Dialect::Postgres => "$1",
    };
    let sql = format!("select * from topics where id = {marker}");
    loco_orm::raw::query::<(i64,)>(&sql.replace('*', "id"))
        .bind(1_i64)
        .all(&tx)
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    let (_, binds) = seen
        .iter()
        .find(|(s, _)| s.contains("from topics where id"))
        .expect("the statement was observed");
    let named: Vec<(&str, i64)> = binds
        .iter()
        .map(|v| ("id", v.as_i64().expect("an integer bind")))
        .collect();
    check("L145", &named);
}

#[tokio::test]
async fn bind_parameter__test_find_one_uses_binds() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let (found, sql) = capture(Topic::find(Id::new(topics::FIRST), &tx)).await;
    found.unwrap();
    check_sql("L151", &sql);
    // `message = calls.find { |args| args[4][:binds].any? { |attr| attr.value == 1 } }`:
    // `check_sql` compares the statement together with its binds ([1, 1]).
}

/// Only the `IN (?, ?, ?)` shape (`L230`, `L231`) is ported. `id IS NULL` (`L216`, `L217`)
/// cannot be written on a NOT NULL `Id` column, an id beyond a bigint (`9223372036854775808`)
/// is not an `i64`, and the raw `Arel.sql("... IN (?)", [1, 2, 3])` (`L250`) has no
/// loco-orm counterpart (raw SQL takes no array bind).
#[tokio::test]
async fn bind_parameter__test_bind_params_to_sql_with_prepared_statements() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = [1_i64, 2, 3].map(Id::<Author>::new);
    let authors = Author::filter(Author::id.in_list(ids));
    let (rows, sql) = capture(authors.all(&tx)).await;
    check_sql("L231", &sql);
    rows.unwrap();
}

// ---- more binds than a statement takes (unit HY, D242) -------------------------------------------

/// A gap on both dialects.
fn hy_gap(slug: &str) -> bool {
    Dialect::ALL.iter().any(|d| known_gap(*d, slug))
}

#[tokio::test]
async fn bind_parameter__test_too_many_binds() {
    // `Topic.where(id: (1 .. bind_params_length).to_a << 2**63)`: the list ends in `2**63`, which
    // is past `i64`, so no `Id<Topic>` can hold it (a typed key is an `i64`). The long-list half
    // is ported in `..._with_query_cache` (D262).
    if hy_gap("in-list-bind-limit") {
        return;
    }
    unreachable!("known gap: in-list-bind-limit");
}

#[tokio::test]
async fn bind_parameter__test_too_many_binds_with_query_cache() {
    // `Topic.where(id: (1 .. bind_params_length + 1).to_a)` through the query cache. Past the
    // driver's variable limit the list is written as literals (D262); 70 000 values is past
    // both SQLite's 32766 and PostgreSQL's 65535.
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let ids = || (1..=70_000_i64).map(Id::<Topic>::new);
    let (all, none) = tx
        .cached(async |cache| {
            let all = Topic::filter(Topic::id.in_list(ids())).count(cache).await;
            let none = Topic::filter(Topic::id.not_in_list(ids()))
                .count(cache)
                .await;
            (all, none)
        })
        .await;
    check("L123", &all);
    check("L126", &none);
}
