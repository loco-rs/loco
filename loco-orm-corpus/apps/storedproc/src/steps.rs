//! Storedproc steps S01..S12 (D2000): database views as read-only models (keyed and keyless), a view over
//! the base tables' changes, a schema-qualified view and a materialized view with its refresh (PostgreSQL;
//! SQLite answers `null`), a query over a subquery (`from`), a common table expression and a recursive one.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use loco_orm::{Dialect, Select};
use serde_json::{json, Value};

use crate::schema::{
    Author, AuthorStat, AuthorTotal, Category, Hot, PopularPost, Post, PublishedPost, Tree,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "S01" => s01, "S02" => s02, "S03" => s03, "S04" => s04, "S05" => s05, "S06" => s06,
    "S07" => s07, "S08" => s08, "S09" => s09, "S10" => s10, "S11" => s11, "S12" => s12,
}

fn n<M>(id: Id<M>) -> i64 {
    id.into_inner()
}

fn pg(db: &Db) -> bool {
    db.dialect() == Dialect::Postgres
}

/// S01 a view read like a table.
async fn s01(db: &Db) -> Value {
    let rows = PublishedPost::query()
        .order(PublishedPost::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|p| json!([n(p.id), p.author_id, p.title, p.views]))
        .collect::<Vec<_>>())
}

/// S02 conditions, order, limit and counts on a view.
async fn s02(db: &Db) -> Value {
    let top: Vec<(String, i32)> = PublishedPost::filter(PublishedPost::views.gt(50))
        .order(PublishedPost::views.desc())
        .limit(3)
        .select((PublishedPost::title, PublishedPost::views))
        .all(db)
        .await
        .unwrap();
    json!({
        "top": top,
        "count": PublishedPost::query().count(db).await.unwrap(),
        "exists": PublishedPost::filter(PublishedPost::views.gt(1000)).exists(db).await.unwrap(),
        "sum": PublishedPost::query().sum(PublishedPost::views, db).await.unwrap(),
    })
}

/// S03 `find` on a view with a key, and the miss.
async fn s03(db: &Db) -> Value {
    let hit = PublishedPost::find(Id::from(4), db).await.unwrap();
    let miss = PublishedPost::find(Id::from(2), db)
        .await
        .err()
        .map(|e| e.label());
    json!({"hit": [hit.title, hit.views], "miss": miss})
}

/// S04 a view that aggregates, with no key.
async fn s04(db: &Db) -> Value {
    let rows = AuthorStat::query()
        .order(AuthorStat::author_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|r| json!([r.author_id, r.posts_count, r.total_views]))
        .collect::<Vec<_>>())
}

/// S05 a view follows its base tables.
async fn s05(db: &Db) -> Value {
    let before = PublishedPost::query().count(db).await.unwrap();
    let post = Post::new()
        .set(Post::author_id, Id::<Author>::from(3))
        .set(Post::title, "tmp")
        .set(Post::status, "published")
        .set(Post::views, 5)
        .create(db)
        .await
        .unwrap();
    let during = PublishedPost::query().count(db).await.unwrap();
    let stats: Vec<(i64, i64)> = AuthorStat::filter(AuthorStat::author_id.eq(3))
        .select((AuthorStat::posts_count, AuthorStat::total_views))
        .all(db)
        .await
        .unwrap();
    post.destroy(db).await.unwrap();
    let after = PublishedPost::query().count(db).await.unwrap();
    json!({"before": before, "during": during, "stats": stats, "after": after})
}

/// S06 a materialized view is stale until it is refreshed (PostgreSQL).
async fn s06(db: &Db) -> Value {
    if !pg(db) {
        return Value::Null;
    }
    let stale = PopularPost::query().count(db).await.unwrap();
    raw::execute("REFRESH MATERIALIZED VIEW reports.popular_posts")
        .run(db)
        .await
        .unwrap();
    let fresh = PopularPost::query().count(db).await.unwrap();
    let titles: Vec<String> = PopularPost::query()
        .order(PopularPost::id)
        .select(PopularPost::title)
        .all(db)
        .await
        .unwrap();
    json!({"stale": stale, "fresh": fresh, "titles": titles})
}

/// S07 a view in another schema (PostgreSQL).
async fn s07(db: &Db) -> Value {
    if !pg(db) {
        return Value::Null;
    }
    let rows = AuthorTotal::query()
        .order(AuthorTotal::name)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|r| json!([r.name, r.n]))
        .collect::<Vec<_>>())
}

/// S08 a query over a subquery: `Post.from(Post.where(..), :posts)`.
async fn s08(db: &Db) -> Value {
    let inner = Post::filter(Post::status.eq("published"));
    let ids: Vec<Id<Post>> = Post::query()
        .from_query(inner)
        .filter(Post::views.gt(50))
        .order(Post::id)
        .select(Post::id)
        .all(db)
        .await
        .unwrap();
    json!(ids.into_iter().map(n).collect::<Vec<_>>())
}

/// S09 a common table expression joined to the model.
async fn s09(db: &Db) -> Value {
    let hot = Query::<Hot>::cte(Post::filter(Post::views.ge(100)).select(Post::id));
    let ids: Vec<Id<Post>> = Post::query()
        .with_cte(&hot)
        .join_on::<Hot, _, _>(Hot::id.eq(Post::id))
        .order(Post::id)
        .select(Post::id)
        .all(db)
        .await
        .unwrap();
    json!(ids.into_iter().map(n).collect::<Vec<_>>())
}

fn walk(anchor: Select<Category, (Id<Category>, i32)>) -> Query<Tree> {
    Query::<Tree>::recursive_cte(anchor, |t| {
        t.join_on::<Category, _, _>(Category::parent_id.eq(Tree::id))
            .select((Category::id, Tree::depth + 1))
    })
}

/// S10 a recursive common table expression: a subtree with depths.
async fn s10(db: &Db) -> Value {
    let anchor = Category::filter(Category::id.eq(Id::<Category>::from(2)))
        .select((Category::id, val(0i32)));
    let rows: Vec<(Id<Category>, i32)> = walk(anchor)
        .order((Tree::depth, Tree::id))
        .select((Tree::id, Tree::depth))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, d)| [n(i), d as i64])
        .collect::<Vec<_>>())
}

/// S11 a view joined to a table.
async fn s11(db: &Db) -> Value {
    let rows: Vec<(String, String)> = Post::query()
        .join_on::<PublishedPost, _, _>(PublishedPost::id.eq(Post::id))
        .joins(Post::author)
        .order(Post::id)
        .select((Author::name, Post::title))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// S12 the columns a view model knows.
async fn s12(_db: &Db) -> Value {
    json!({
        "published": PublishedPost::COLUMNS.iter().map(|c| c.name).collect::<Vec<_>>(),
        "stats": AuthorStat::COLUMNS.iter().map(|c| c.name).collect::<Vec<_>>(),
    })
}
