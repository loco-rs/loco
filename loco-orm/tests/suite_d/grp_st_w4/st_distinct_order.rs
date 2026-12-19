//! `SELECT DISTINCT` with an `ORDER BY` outside the select list. Rails sends the statement as written, so PostgreSQL rejects it
//! (`ORDER BY expressions must appear in select list`) and SQLite answers (D1947, queue 197; was a PG rewrite, D1416).
//! The limited-ids select of an eager load keeps the `alias_N` columns (`render::mut_tests`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "st_dist_posts")]
pub struct DPost {
    pub id: Id<DPost>,
    pub title: String,
    pub updater_id: Option<i64>,
}

#[tokio::test]
async fn distinct_with_order_outside_select_list() {
    let dir = scratch::path(format!("st_dist_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut urls = vec![format!("sqlite://{}/d.sqlite3?mode=rwc", dir.display())];
    if let Ok(url) = crate::common::pg_url() {
        urls.push(url);
    }
    for url in urls {
        run(&url).await;
    }
}

async fn run(url: &str) {
    let db = Db::connect(url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS st_dist_posts")
        .run()
        .on(&db)
        .await
        .unwrap();
    let pk = if url.starts_with("sqlite") {
        "integer primary key autoincrement"
    } else {
        "bigserial primary key"
    };
    raw::execute(&format!(
        "CREATE TABLE st_dist_posts (id {pk}, title text not null, updater_id bigint)"
    ))
    .run()
    .on(&db)
    .await
    .unwrap();
    for (t, u) in [("a", 1), ("b", 3), ("c", 2), ("a", 1)] {
        DPost::new()
            .set(DPost::title, t)
            .set(DPost::updater_id, Some(u))
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    let titles = DPost::query()
        .distinct()
        .order(DPost::updater_id.desc())
        .select(DPost::title)
        .all()
        .on(&db)
        .await;
    if url.starts_with("sqlite") {
        assert_eq!(titles.unwrap(), ["b", "c", "a"]);
    } else {
        let err = titles.unwrap_err().to_string();
        assert!(
            err.contains("ORDER BY expressions must appear in select list"),
            "{err}"
        );
    }
}
