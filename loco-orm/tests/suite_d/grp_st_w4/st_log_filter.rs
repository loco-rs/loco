//! SQL log bind filtering: a default filter masks the bind, and the log shows it
//! again once the filter is reset.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::filter::{set_default, AttrFilter};
use loco_orm::prelude::*;
use loco_orm::raw;

/// The default filters are process-wide, so the tests that set them take turns.
static TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn bind_is_masked_only_while_the_filter_is_set() {
    let _turn = TURN.lock().await;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE users (id INTEGER PRIMARY KEY, auth_token TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let sink = Arc::clone(&lines);
    db.on_statement(move |e| {
        if e.sql().contains("from users")
            && let Some(line) = e.log_line()
        {
            sink.lock().unwrap().push(line);
        }
    });
    let sql = "select id from users where \"auth_token\" = ?";
    {
        let _filters = set_default([AttrFilter::name_contains("auth")]);
        raw::query::<(i64,)>(sql)
            .bind("abcd".to_owned())
            .all()
            .on(&db)
            .await
            .unwrap();
    }
    raw::query::<(i64,)>(sql)
        .bind("abcd".to_owned())
        .all()
        .on(&db)
        .await
        .unwrap();
    let lines = lines.lock().unwrap();
    assert!(
        lines[0].ends_with(r#"[["auth_token", "[FILTERED]"]]"#),
        "{}",
        lines[0]
    );
    assert!(
        lines[1].ends_with(r#"[["auth_token", "abcd"]]"#),
        "{}",
        lines[1]
    );
}

/// A refused value of a filtered column is not in the error, whether this side refuses it or the
/// server does; that of another column is.
#[tokio::test]
async fn a_refused_value_of_a_filtered_column_is_not_in_the_error() {
    let _turn = TURN.lock().await;
    async fn refuse<T: loco_orm::types::SqlType + Clone>(
        db: &Db,
        cast: &str,
        value: T,
        digits: &str,
    ) {
        for sql in [
            "DROP TABLE IF EXISTS refused",
            "CREATE TABLE refused (pin_code decimal, shown_code decimal)",
        ] {
            raw::execute(sql).run().on(db).await.unwrap();
        }
        for (column, shown) in [("pin_code", false), ("shown_code", true)] {
            let sql = format!(r#"INSERT INTO "refused" ("{column}") VALUES ({cast})"#);
            let error = raw::execute(&sql)
                .bind(value.clone())
                .run()
                .on(db)
                .await
                .unwrap_err();
            for text in [error.to_string(), format!("{error:?}")] {
                assert_eq!(text.contains(digits), shown, "{column}: {text}");
            }
        }
    }
    let _filters = set_default([AttrFilter::name_contains("pin_code")]);
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let precise: loco_orm::Decimal = "12345678901234567.891234".parse().unwrap();
    refuse(&db, "?", precise, "12345678901234567").await;
    if let Ok(url) = crate::common::pg_url() {
        let db = Db::connect(&url).await.unwrap();
        let long = "98765432109".to_owned();
        refuse(&db, "$1::text::int", long, "98765432109").await;
    }
}
