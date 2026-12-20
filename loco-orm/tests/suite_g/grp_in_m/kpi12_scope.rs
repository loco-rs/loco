//! KPI 12: `select.scope` (a named, reusable scope composed into a query) over a soft-delete
//! model, under the pool and a transaction, on SQLite and, when `ORM_PG_URL` is set, PostgreSQL.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, SessionValue};

#[model(table_name = "kq_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub views: i64,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Post {
    /// A condition scope.
    fn popular() -> Cond<Self> {
        Self::views.ge(10)
    }
    /// A query scope.
    fn top(q: Query<Self>) -> Query<Self> {
        q.order(Self::views.desc()).limit(2)
    }
}

async fn each_db() -> scratch::Held<Vec<(&'static str, Db)>> {
    let sqlite = "CREATE TABLE kq_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
        views INTEGER NOT NULL, deleted_at TEXT, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)";
    let pg = "CREATE TABLE kq_posts (id bigserial PRIMARY KEY, title text NOT NULL, views bigint NOT NULL, \
        deleted_at timestamptz, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)";
    let mut out = Vec::new();
    let path = scratch::path(format!("kq_{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let db = Db::connect(&format!("sqlite://{}?mode=rwc", path.display()))
        .await
        .unwrap();
    raw::execute(sqlite).run().on(&db).await.unwrap();
    out.push(("sqlite", db));
    if let Ok(url) = crate::common::pg_server_url() {
        let admin = Db::connect(&url).await.unwrap();
        for sql in [
            "DROP SCHEMA IF EXISTS kq_scope CASCADE",
            "CREATE SCHEMA kq_scope",
        ] {
            raw::execute(sql).run().on(&admin).await.unwrap();
        }
        let db = Db::connect_with(
            ConnectOptions::new(&url)
                .session_variable("search_path", SessionValue::Text("kq_scope".into())),
        )
        .await
        .unwrap();
        raw::execute(pg).run().on(&db).await.unwrap();
        out.push(("postgres", db));
    }
    scratch::Held::new(out, [path])
}

async fn exercise<E: loco_orm::Primary>(d: &str, ex: &E) -> Result<()> {
    let mut ids = Vec::new();
    for (title, views) in [("a", 5), ("b", 50), ("c", 30), ("d", 12), ("e", 99)] {
        ids.push(
            Post::new()
                .set(Post::title, title)
                .set(Post::views, views)
                .create()
                .on(ex)
                .await?
                .id,
        );
    }
    // soft-delete the most viewed post: scopes never see it
    Post::find(ids[4]).on(ex).await?.destroy().on(ex).await?;

    let popular: Vec<String> = Post::filter(Post::popular())
        .order(Post::views)
        .all()
        .on(ex)
        .await?
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(popular, ["d", "c", "b"], "{d}: condition scope");

    let top: Vec<String> = Post::query()
        .filter(Post::popular())
        .scope(Post::top)
        .all()
        .on(ex)
        .await?
        .into_iter()
        .map(|p| p.title)
        .collect();
    assert_eq!(top, ["b", "c"], "{d}: condition and query scope compose");

    let n = Post::query().scope(Post::top).count().on(ex).await?;
    assert!(n <= 2, "{d}: {n}");
    // the same scopes over the deleted rows
    let gone = Post::query()
        .only_deleted()
        .filter(Post::popular())
        .all()
        .on(ex)
        .await?;
    assert_eq!(gone.len(), 1, "{d}");
    assert_eq!(gone[0].title, "e", "{d}");
    Ok(())
}

#[tokio::test]
async fn s_scope() {
    for (d, db) in each_db().await {
        exercise(d, &db)
            .await
            .unwrap_or_else(|e| panic!("{d}: pool: {e:?}"));
        // clean for the transaction run
        raw::execute("DELETE FROM kq_posts")
            .run()
            .on(&db)
            .await
            .unwrap();
        db.transaction(async |t| exercise(d, t).await)
            .await
            .unwrap_or_else(|e| panic!("{d}: tx: {e:?}"));
    }
}
