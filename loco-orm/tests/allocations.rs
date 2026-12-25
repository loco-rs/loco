//! How many allocations a call makes, on both databases: per statement, and per row. A copy that
//! comes back shows here as a number, whatever the machine.
//!
//! A limit is the count of today, with room on SQLite, whose rows come from a thread of their own,
//! so a count differs a little from run to run. When a change lowers a count, lower its limit.

#[path = "w4_support/common.rs"]
mod common;

use std::future::Future;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::statement_cache::StatementCache;
use loco_orm::Dialect;

#[model(table_name = "alloc_posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub body: String,
}

#[model(table_name = "alloc_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub text: String,
}

#[model(table_name = "alloc_places", primary_key = (row_no, col_no))]
pub struct Place {
    pub row_no: i64,
    pub col_no: i64,
    pub name: String,
}

const POSTS: i64 = 300;

async fn tables(db: &Db) {
    let id = match db.dialect() {
        Dialect::Postgres => "bigserial PRIMARY KEY",
        _ => "integer PRIMARY KEY AUTOINCREMENT",
    };
    for sql in [
        format!("CREATE TABLE alloc_posts (id {id}, title text NOT NULL, body text NOT NULL)"),
        format!("CREATE TABLE alloc_comments (id {id}, post_id bigint NOT NULL, text text NOT NULL)"),
        "CREATE TABLE alloc_places (row_no bigint, col_no bigint, name text NOT NULL, PRIMARY KEY (row_no, col_no))".to_owned(),
        "INSERT INTO alloc_places VALUES (1, 2, 'a')".to_owned(),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
    let rows: Vec<String> = (1..=POSTS)
        .map(|i| format!("('title {i}', 'body')"))
        .collect();
    let children: Vec<String> = (1..=POSTS).map(|i| format!("({i}, 'text')")).collect();
    for sql in [
        format!(
            "INSERT INTO alloc_posts (title, body) VALUES {}",
            rows.join(", ")
        ),
        format!(
            "INSERT INTO alloc_comments (post_id, text) VALUES {}",
            children.join(", ")
        ),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

/// What one database is measured with: everything runs on this thread.
struct Target {
    name: &'static str,
    db: Db,
    runtime: tokio::runtime::Runtime,
}

impl Target {
    fn new(name: &'static str, connect: impl Future<Output = Option<Db>>) -> Option<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let db = runtime.block_on(async {
            let db = connect.await?;
            tables(&db).await;
            Some(db)
        })?;
        Some(Self { name, db, runtime })
    }

    /// The fewest allocations of several calls: the first ones fill the caches.
    fn count<T, F: Future<Output = Result<T>>>(&self, call: impl Fn(Db) -> F) -> u64 {
        self.runtime.block_on(async {
            for _ in 0..5 {
                call(self.db.clone()).await.unwrap();
            }
        });
        (0..5)
            .map(|_| {
                allocation_counter::measure(|| {
                    self.runtime
                        .block_on(async { drop(call(self.db.clone()).await.unwrap()) });
                })
                .count_total
            })
            .min()
            .unwrap()
    }

    /// Allocations for each row more, in hundredths.
    fn per_row<T, F: Future<Output = Result<T>>>(&self, call: impl Fn(Db, i64) -> F) -> u64 {
        let few = self.count(|db| call(db, 100));
        self.count(|db| call(db, 300)).saturating_sub(few) / 2
    }

    fn at_most(&self, what: &str, count: u64, sqlite: u64, postgres: u64) {
        let limit = if self.name == "sqlite" {
            sqlite
        } else {
            postgres
        };
        println!("{} {what}: {count} (limit {limit})", self.name);
        assert!(
            count <= limit,
            "{} {what}: {count} allocations, the limit is {limit}",
            self.name
        );
    }
}

fn targets(name: &str) -> Vec<Target> {
    let sqlite = Target::new("sqlite", async {
        Some(Db::connect("sqlite::memory:").await.unwrap())
    });
    let postgres = Target::new("postgres", common::pg(name));
    sqlite.into_iter().chain(postgres).collect()
}

fn post(id: i64) -> Id<Post> {
    Id::new(id)
}

#[test]
fn a_find_allocates_little() {
    for t in targets("alloc_find") {
        let count = t.count(|db| async move { Post::find(post(7)).on(&db).await });
        t.at_most("find", count, 14, 10);
        let count = t.count(|db| async move { Post::find_by(Post::id.eq(post(7))).on(&db).await });
        t.at_most("find_by", count, 21, 22);
        let count = t.count(|db| async move { Place::find((1, 2)).on(&db).await });
        t.at_most("find by a composite key", count, 14, 10);
    }
}

#[test]
fn a_list_allocates_only_its_values_for_each_row() {
    for t in targets("alloc_list") {
        let list = |db: Db, n: i64| async move {
            Post::query()
                .order(Post::id)
                .limit(n.unsigned_abs())
                .all()
                .on(&db)
                .await
        };
        t.at_most("list of 100", t.count(|db| list(db, 100)), 260, 335);
        t.at_most("list, 100 rows more", t.per_row(list), 230, 315);
    }
}

#[test]
fn find_many_copies_no_row() {
    for t in targets("alloc_find_many") {
        let many = |db: Db, n: i64| async move { Post::find_many((1..=n).map(post)).on(&db).await };
        t.at_most("find_many, 100 rows more", t.per_row(many), 245, 320);
    }
}

#[test]
fn a_preload_allocates_only_its_values_for_each_row() {
    for t in targets("alloc_preload") {
        let preload = |db: Db, n: i64| async move {
            Post::query()
                .includes(Post::comments)
                .order(Post::id)
                .limit(n.unsigned_abs())
                .all()
                .on(&db)
                .await
        };
        t.at_most("preload of 100", t.count(|db| preload(db, 100)), 530, 690);
        t.at_most("preload, 100 parents more", t.per_row(preload), 465, 620);
    }
}

#[test]
fn a_write_allocates_little() {
    for t in targets("alloc_write") {
        let count = t.count(|db| async move {
            Post::new()
                .set(Post::title, "new")
                .set(Post::body, "body")
                .create()
                .on(&db)
                .await
        });
        t.at_most("insert", count, 27, 27);
        let row = t
            .runtime
            .block_on(async { Post::find(post(7)).on(&t.db).await.unwrap() });
        let n = std::cell::Cell::new(1000);
        let count = t.count(|db| {
            n.set(n.get() + 1);
            let change = row
                .clone()
                .into_change()
                .set(Post::title, format!("title {}", n.get()));
            async move { change.update().on(&db).await }
        });
        t.at_most("update of one column", count, 99, 99);
    }
}

#[test]
fn a_cached_statement_copies_only_its_values() {
    for t in targets("alloc_cached") {
        let cached =
            StatementCache::<Post, (String,)>::new(|(title,)| Post::filter(Post::title.eq(title)));
        let cached = &cached;
        let count =
            t.count(|db| async move { cached.execute(("title 7".to_owned(),)).on(&db).await });
        t.at_most("StatementCache::execute", count, 22, 23);
    }
}
