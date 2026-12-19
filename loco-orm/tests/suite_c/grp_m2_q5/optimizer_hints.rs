//! D660: `optimizer_hints` (Rails `adapters/postgresql/optimizer_hints_test.rb`): the hint is the
//! first thing after `SELECT`, survives `count` over a limited query, is sanitized, comes off
//! with `unscope(Clause::OptimizerHints)` and follows `or` from the left side only. SQLite
//! always; Postgres when `ORM_PG_URL` is set (the hint is a plain comment without
//! `pg_hint_plan`, so the statements still run).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::{Clause, Dialect};

#[model(table_name = "oh_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: i32,
}

const BOTH: [Dialect; 2] = [Dialect::Sqlite, Dialect::Postgres];

fn hinted() -> Query<Post> {
    Post::query().optimizer_hints("SeqScan(oh_posts)")
}

#[test]
fn the_hint_follows_select() {
    for d in BOTH {
        let sql = hinted()
            .select(Post::id)
            .filter(Post::author_id.in_list([0, 1]))
            .to_sql(d)
            .unwrap();
        assert!(sql.starts_with("SELECT /*+ SeqScan(oh_posts) */ "), "{sql}");
    }
}

#[test]
fn the_hint_is_sanitized() {
    for d in BOTH {
        let sql = Post::query()
            .optimizer_hints("/*+ SeqScan(oh_posts) */")
            .to_sql(d)
            .unwrap();
        assert!(sql.starts_with("SELECT /*+ SeqScan(oh_posts) */ "), "{sql}");
        let sql = Post::query()
            .optimizer_hints("**// \"oh_posts\".*, //**")
            .to_sql(d)
            .unwrap();
        // Rails' own sanitizer spaces the inner delimiters apart (`*/` -> `* /`, `/*` -> `/ *`).
        assert!(
            sql.starts_with("SELECT /*+ ** // \"oh_posts\".*, // ** */ "),
            "{sql}"
        );
    }
}

#[test]
fn unscope_takes_the_hint_off() {
    for d in BOTH {
        let sql = hinted()
            .filter(Post::author_id.in_list([0, 1]))
            .unscope(Clause::OptimizerHints)
            .select(Post::id)
            .to_sql(d)
            .unwrap();
        assert!(sql.starts_with("SELECT \"oh_posts\".\"id\""), "{sql}");
    }
}

#[test]
fn or_keeps_the_left_hint_only() {
    for d in BOTH {
        let sql = hinted().or(Post::query()).to_sql(d).unwrap();
        assert!(sql.starts_with("SELECT /*+ SeqScan(oh_posts) */ "), "{sql}");
        let sql = hinted()
            .or(Post::query().optimizer_hints("IndexScan(oh_posts)"))
            .to_sql(d)
            .unwrap();
        assert!(sql.contains("/*+ SeqScan(oh_posts) */"), "{sql}");
        assert!(!sql.contains("IndexScan"), "{sql}");
        let sql = Post::query()
            .or(Post::query().optimizer_hints("IndexScan(oh_posts)"))
            .to_sql(d)
            .unwrap();
        assert!(!sql.contains("IndexScan"), "{sql}");
    }
}

#[tokio::test]
async fn count_over_a_limited_hinted_query() {
    for db in common::dbs("oh_hints").await {
        loco_orm::raw::execute(
            "CREATE TABLE oh_posts (id INTEGER PRIMARY KEY, author_id INTEGER NOT NULL)",
        )
        .run()
        .on(&db)
        .await
        .unwrap_or_default();
        for i in 0..8 {
            loco_orm::raw::execute(&format!(
                "INSERT INTO oh_posts (id, author_id) VALUES ({}, {})",
                i + 1,
                i % 2
            ))
            .run()
            .on(&db)
            .await
            .unwrap_or_default();
        }
        let q = hinted().filter(Post::author_id.in_list([0, 1])).limit(5);
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = seen.clone();
        db.on_statement(move |e| sink.lock().unwrap().push(e.sql().trim().to_owned()));
        assert_eq!(q.clone().count().on(&db).await.unwrap(), 5);
        // Rails: the counting statement starts with the hint too (`\ASELECT /\*\+ ..`).
        let counted = seen.lock().unwrap().last().cloned().unwrap();
        assert!(
            counted.starts_with("SELECT /*+ SeqScan(oh_posts) */ COUNT(*) FROM (SELECT \""),
            "{counted}"
        );
        assert_eq!(counted.matches("SeqScan").count(), 1, "{counted}");
        // The hinted statement runs, and EXPLAIN shows a plan.
        let plan = q.explain().on(&db).await.unwrap();
        assert!(!plan.is_empty(), "{plan}");
    }
}
