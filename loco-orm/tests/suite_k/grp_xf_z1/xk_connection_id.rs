//! `QueryContext::connection` (XK, D3036/D3037): a dedicated connection names the pooled slot it holds, as Rails'
//! `context[:connection]` names the leased adapter. Two connections held at once differ; a slot leased again after
//! it was returned has the same id; an explicit `with_connection` is not overridden. SQLite always, PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryContext, QueryLogs, Tag, TagName, TagValue};
use loco_orm::raw;

const SEEN: TagName = TagName::new("conn");

async fn ids(db: &Db) {
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    assert_ne!(a.id(), b.id(), "two held connections are two slots");
    let (first, second) = (a.id(), b.id());
    drop(a);
    drop(b);
    let again = db.acquire().await.unwrap();
    // the pool hands an idle slot back out: the same connection, the same id
    assert!(again.id() == first || again.id() == second);

    // The tag sees the executing connection, or the one the context names.
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    db.set_query_logs(
        QueryLogs::new().tag(Tag::from_context(SEEN, move |context| {
            sink.lock().unwrap().push(context.connection());
            Some(TagValue::Bool(true))
        })),
    );
    raw::execute("SELECT 1").run().on(&again).await.unwrap();
    let named = db.with_query_context(QueryContext::new().with_connection(first));
    let held = named.acquire().await.unwrap();
    raw::execute("SELECT 1").run().on(&held).await.unwrap();
    let seen = log.lock().unwrap().clone();
    assert_eq!(seen[0], Some(again.id()));
    assert_eq!(seen[1], Some(first));
    // a pooled handle has no one connection
    raw::execute("SELECT 1").run().on(db).await.unwrap();
    assert_eq!(log.lock().unwrap().last().copied().flatten(), None);
}

#[tokio::test]
async fn connection_ids() {
    let path = scratch::path(format!("xk_cid_{}.sqlite3", std::process::id()));
    let db = Db::connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap();
    ids(&db).await;
    drop(db);
    let _ = std::fs::remove_file(&path);
    if let Ok(url) = crate::common::pg_url() {
        let db = Db::connect(&url).await.unwrap();
        ids(&db).await;
    }
}
