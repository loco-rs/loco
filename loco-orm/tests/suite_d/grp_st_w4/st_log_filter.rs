//! SQL log bind filtering (unit ST, D1010): a default filter masks the bind, and the log shows it
//! again once the filter is reset.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::filter::{set_default, AttrFilter};
use loco_orm::prelude::*;
use loco_orm::raw;

#[tokio::test]
async fn bind_is_masked_only_while_the_filter_is_set() {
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
