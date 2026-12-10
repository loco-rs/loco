//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::write::HasManyOf;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A02", |db| Box::pin(a02(db))),
    ("A03", |db| Box::pin(a03(db))),
    ("A04", |db| Box::pin(a04(db))),
    ("A05", |db| Box::pin(a05(db))),
    ("A06", |db| Box::pin(a06(db))),
];

/// `has_many :posts do .. end`: the block's methods, a trait on that relation's proxy.
trait PostsExtension {
    fn recent(&self, n: u64) -> Query<Post>;
    fn by_status(&self, status: &str) -> Query<Post>;
    async fn titles<E: Executor>(&self, db: &E) -> Vec<String>;
    fn owner_name(&self) -> String;
}

impl PostsExtension for HasManyOf<'_, author::posts> {
    fn recent(&self, n: u64) -> Query<Post> {
        self.query().order_by(Post::id.desc()).limit(n)
    }
    fn by_status(&self, status: &str) -> Query<Post> {
        self.query().filter(Post::status.eq(status))
    }
    async fn titles<E: Executor>(&self, db: &E) -> Vec<String> {
        self.query()
            .order_by(Post::id)
            .select(Post::title)
            .all(db)
            .await
            .unwrap()
    }
    fn owner_name(&self) -> String {
        self.owner().name.clone()
    }
}

/// `extending(Counted)`: a trait on the query of posts.
trait Counted {
    async fn count_by_status<E: Executor>(self, db: &E) -> Value;
}

impl<L> Counted for Query<Post, Post, L> {
    async fn count_by_status<E: Executor>(self, db: &E) -> Value {
        let rows: Vec<(String, i64)> = self
            .group_by(Post::status)
            .order_by(Post::status)
            .select((Post::status, loco_orm::sql::count()))
            .all(db)
            .await
            .unwrap();
        let map: serde_json::Map<String, Value> =
            rows.into_iter().map(|(s, n)| (s, json!(n))).collect();
        Value::Object(map)
    }
}

async fn titles(q: Query<Post>, db: &Db) -> Vec<String> {
    q.order_by(Post::id)
        .select(Post::title)
        .all(db)
        .await
        .unwrap()
}

/// A01 extension methods per author.
async fn a01(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    for author in Author::query().order_by(Author::id).all(db).await.unwrap() {
        let posts = author.assoc(Author::posts);
        let recent = titles(posts.recent(2), db).await;
        let mut recent_ordered: Vec<String> = posts
            .recent(2)
            .order_by(Post::id.desc())
            .select(Post::title)
            .all(db)
            .await
            .unwrap();
        recent_ordered.truncate(2);
        let _ = recent;
        let draft = titles(posts.by_status("draft"), db).await;
        out.insert(
            author.name.clone(),
            json!({"recent": recent_ordered, "draft": draft, "titles": posts.titles(db).await}),
        );
    }
    Value::Object(out)
}

/// A02 `proxy_association.owner`.
async fn a02(db: &Db) -> Value {
    let mut names = Vec::new();
    for author in Author::query().order_by(Author::id).all(db).await.unwrap() {
        names.push(author.assoc(Author::posts).owner_name());
    }
    json!({"owner_names": names})
}

/// A03 `->(author) { where("views > ?", author.threshold) }`.
async fn a03(db: &Db) -> Value {
    let mut counts = serde_json::Map::new();
    for author in Author::query().order_by(Author::id).all(db).await.unwrap() {
        let n = author.related(Author::big_posts).count(db).await.unwrap();
        counts.insert(author.name.clone(), json!(n));
    }
    let ann = Author::find(1, db).await.unwrap();
    let sql = ann
        .related(Author::big_posts)
        .to_sql_inline(db.dialect())
        .unwrap();
    json!({"counts": counts, "sql": sql})
}

/// A04 collection methods on a scoped association.
async fn a04(db: &Db) -> Value {
    let ann = Author::find(1, db).await.unwrap();
    let cy = Author::find(3, db).await.unwrap();
    let published = ann.assoc(Author::published_posts);
    let first = published
        .query()
        .order_by(Post::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({
        "count": ann.related(Author::published_posts).count(db).await.unwrap(),
        "size": published.size(db).await.unwrap(),
        "exists": published.query().exists(db).await.unwrap(),
        "none_exists": cy.assoc(Author::published_posts).query().exists(db).await.unwrap(),
        "first": first.title,
        "where_count": published.query().filter(Post::views.gt(8)).count(db).await.unwrap(),
        "pluck": titles(published.query(), db).await,
        "sql": published.query().to_sql_inline(db.dialect()).unwrap(),
    })
}

/// A05 build and create through a scoped association.
async fn a05(db: &Db) -> Value {
    let cy = Author::find(3, db).await.unwrap();
    let published = cy.assoc(Author::published_posts);
    let built = published.build(Post::new().title("b1"));
    let created = published.create(Post::new().title("c1"), db).await.unwrap();
    let stored: Vec<(String, String)> = Post::query()
        .filter(Post::author_id.eq(Id::<Author>::new(3)))
        .order_by(Post::id)
        .select((Post::title, Post::status))
        .all(db)
        .await
        .unwrap();
    json!({
        "built": [built.get(Post::status), built.get(Post::author_id).map(|id| i64::from(*id.get())), true],
        "created": [created.status, true],
        "stored": stored,
    })
}

/// A06 `extending(Counted)` chained with `where`.
async fn a06(db: &Db) -> Value {
    let ann = Author::find(1, db).await.unwrap();
    let posts = ann.assoc(Author::posts);
    json!({
        "all": posts.query().count_by_status(db).await,
        "big": posts.query().filter(Post::views.gt(5)).count_by_status(db).await,
    })
}
