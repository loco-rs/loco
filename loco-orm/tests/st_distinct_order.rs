//! `postgresql_adapter_test#test_columns_for_distinct_*` (unit ST, D1416).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "st_dist_posts")]
pub struct DPost {
    pub id: Id<DPost>,
    pub title: String,
    pub updater_id: Option<i64>,
}

#[tokio::test]
async fn distinct_with_order_outside_select_list() {
    let dir = std::env::temp_dir().join(format!("st_dist_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut urls = vec![format!("sqlite://{}/d.sqlite3?mode=rwc", dir.display())];
    if let Ok(url) = std::env::var("ORM_PG_URL") {
        urls.push(url);
    }
    for url in urls {
        run(&url).await;
    }
}

async fn run(url: &str) {
    let db = Db::connect(url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS st_dist_posts")
        .run(&db)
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
    .run(&db)
    .await
    .unwrap();
    for (t, u) in [("a", 1), ("b", 3), ("c", 2), ("a", 1)] {
        DPost::new()
            .title(t)
            .updater_id(Some(u))
            .create(&db)
            .await
            .unwrap();
    }
    let titles: Vec<String> = DPost::query()
        .distinct()
        .order_by(DPost::updater_id.desc())
        .select(DPost::title)
        .all(&db)
        .await
        .unwrap();
    assert_eq!(titles, ["b", "c", "a"]);
}
