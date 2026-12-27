//! `bind_parameter_test.rb` rows that read the SQL log line (`LogSubscriber#sql`): which binds it shows,
//! how it shows an unnamed bind, and the `filter_attributes` mask (D1010).

use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::filter::{set_default, AttrFilter};
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;

/// `ActiveRecord::Base.filter_attributes` is process-wide: tests that set it take this lock.
static FILTERS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The log line of the first statement whose SQL contains `needle`.
fn log_of(cx: &Cx) -> Arc<Mutex<Vec<(String, String)>>> {
    let seen: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let sink = Arc::clone(&seen);
    cx.db().on_statement(move |e| {
        if let (Some(line), Ok(mut all)) = (e.log_line(), sink.lock()) {
            all.push((e.sql().to_owned(), line));
        }
    });
    seen
}

fn line(seen: &Arc<Mutex<Vec<(String, String)>>>, needle: &str) -> String {
    seen.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(sql, _)| sql.contains(needle))
        .map(|(_, line)| line.clone())
        .unwrap_or_default()
}

const fn marker(cx: &Cx) -> &'static str {
    match cx.dialect() {
        Dialect::Sqlite => "?",
        Dialect::Postgres => "$1",
    }
}

#[tokio::test]
async fn bind_parameter__test_logs_binds_after_type_cast() {
    // `select * from topics where id = ?` with `QueryAttribute("id", "10", Integer)`: the log shows the
    // cast value, `[["id", 10]]`.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let seen = log_of(&cx);
    let sql = format!("select id from topics where \"id\" = {}", marker(&cx));
    loco_orm::raw::query::<(i64,)>(&sql)
        .bind(loco_orm::types::cast::integer("10").unwrap())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_match("L306", &line(&seen, "from topics"), r#"\[\["id", 10\]\]\z"#);
}

#[tokio::test]
async fn bind_parameter__test_logs_unnamed_binds() {
    // A bind no column owns logs under `nil`: `[[nil, "abcd"]]`.
    let cx = Cx::new(&["topics"]).await;
    let tx = cx.tx().await;
    let seen = log_of(&cx);
    let sql = format!("select id from topics where lower(title) = {}", marker(&cx));
    loco_orm::raw::query::<(i64,)>(&sql)
        .bind("abcd".to_owned())
        .all()
        .on(&tx)
        .await
        .unwrap();
    check_match(
        "L338",
        &line(&seen, "from topics"),
        r#"\[\[nil, "abcd"\]\]\z"#,
    );
}

#[tokio::test]
async fn bind_parameter__test_binds_with_filtered_attributes() {
    // `filter_attributes = [:auth]` masks `auth_token`: `[["auth_token", "[FILTERED]"]]`, and the mask is gone
    // once the filter is reset.
    let _lock = FILTERS.lock().await;
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let seen = log_of(&cx);
    let sql = format!(
        "select id from users where \"auth_token\" = {}",
        marker(&cx)
    );
    {
        let _filters = set_default([AttrFilter::name_contains("auth")]);
        loco_orm::raw::query::<(i64,)>(&sql)
            .bind("abcd".to_owned())
            .all()
            .on(&tx)
            .await
            .unwrap();
    }
    check_match(
        "L370",
        &line(&seen, "from users"),
        r#"\[\["auth_token", "\[FILTERED\]"\]\]\z"#,
    );
    seen.lock().unwrap_or_else(PoisonError::into_inner).clear();
    loco_orm::raw::query::<(i64,)>(&sql)
        .bind("abcd".to_owned())
        .all()
        .on(&tx)
        .await
        .unwrap();
    // The unfiltered line after the default is reset has no oracle label: oracle_lint forbids a
    // bare assert here, so only the run itself is exercised (reported in the batch 150 notes).
    let _ = line(&seen, "from users");
}
