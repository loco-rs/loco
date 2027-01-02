//! How many allocations a call makes, on both databases: per statement, and per row. A copy that
//! comes back shows here as a number, whatever the machine.
//!
//! A limit is the count of today, with room on SQLite, whose rows come from a thread of their own:
//! a call allocates twice more each time it waits for that thread, so its count differs a little
//! from run to run. When a change lowers a count, lower its limit.

#[path = "w4_support/common.rs"]
mod common;

use std::future::Future;
use std::sync::OnceLock;

use loco_orm::encryption::{Encrypted, Encryptor, Scheme};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::statement_cache::StatementCache;
use loco_orm::types::SqlType;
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

#[db_enum(text)]
pub enum Kind {
    #[stored("Special")]
    Special,
}

#[model(table_name = "alloc_things", sti(column = kind), callbacks)]
pub struct Thing {
    pub id: Id<Thing>,
    pub body: String,
    pub kind: Option<Kind>,
}

impl Callbacks for Thing {
    fn callbacks(chain: &mut Chain<Self>) {
        for _ in 0..10 {
            chain.validate(|thing, _| assert!(!thing.is_set(Self::id)));
        }
    }
}

#[model(table_name = "alloc_things", sti(column = kind, kinds = [Kind::Special]), callbacks)]
pub struct Special {
    pub id: Id<Special>,
    pub body: String,
    pub kind: Kind,
}

impl Callbacks for Special {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.inherit::<Thing>();
    }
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
        format!("CREATE TABLE alloc_things (id {id}, body text NOT NULL, kind text)"),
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
        self.least(call, |info| info.count_total)
    }

    fn least<T, F: Future<Output = Result<T>>>(
        &self,
        call: impl Fn(Db) -> F,
        of: impl Fn(allocation_counter::AllocationInfo) -> u64,
    ) -> u64 {
        self.runtime.block_on(async {
            for _ in 0..5 {
                call(self.db.clone()).await.unwrap();
            }
        });
        (0..5)
            .map(|_| {
                of(allocation_counter::measure(|| {
                    self.runtime
                        .block_on(async { drop(call(self.db.clone()).await.unwrap()) });
                }))
            })
            .min()
            .unwrap()
    }

    /// The allocations of a usual call, without those of its waits: the first wait for the thread of
    /// SQLite allocates twice, each later one once; a wait for PostgreSQL nothing. The median of many
    /// calls, as now and then one allocates more. How often a call waits depends on the load of the
    /// machine, so calls are not compared by it: a number of waits may come up only once.
    fn count_without_waits<T, F: Future<Output = Result<T>>>(&self, call: impl Fn(Db) -> F) -> u64 {
        self.count(&call);
        let mut counts: Vec<u64> = (0..200)
            .map(|_| {
                let mut waits = 0;
                let count = allocation_counter::measure(|| {
                    self.runtime.block_on(async {
                        let mut call = std::pin::pin!(call(self.db.clone()));
                        let done = std::future::poll_fn(|cx| {
                            let polled = call.as_mut().poll(cx);
                            waits += u64::from(self.name == "sqlite" && polled.is_pending());
                            polled
                        });
                        drop(done.await.unwrap());
                    });
                })
                .count_total;
                count.saturating_sub(if waits == 0 { 0 } else { waits + 1 })
            })
            .collect();
        counts.sort_unstable();
        counts[counts.len() / 2]
    }

    /// Allocations for each row more, in hundredths.
    fn per_row<T, F: Future<Output = Result<T>>>(&self, call: impl Fn(Db, i64) -> F) -> u64 {
        let few = self.count_without_waits(|db| call(db, 100));
        self.count_without_waits(|db| call(db, 300))
            .saturating_sub(few)
            / 2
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
        t.at_most("update of one column", count, 24, 22);
        let stored = t
            .runtime
            .block_on(async { Post::find(post(7)).on(&t.db).await.unwrap() });
        assert_eq!(stored.title, format!("title {}", n.get()));
    }
}

/// A subscriber of statements that only counts them: no copy of a text or a value. The one
/// allocation keeps the line that called; it is made for every database of the process once one of
/// them has a subscriber.
#[test]
fn a_subscriber_that_needs_no_details_copies_nothing() {
    for t in targets("alloc_counted") {
        let find = |db: Db| async move { Post::find(post(7)).on(&db).await };
        let some = |db: Db| async move {
            let ids: Vec<_> = (1..=50).map(post).collect();
            Post::filter(Post::id.in_list(ids))
                .limit(1)
                .all()
                .on(&db)
                .await
        };
        let insert = |db: Db| async move {
            Post::new()
                .set(Post::title, "new")
                .set(Post::body, "body")
                .create()
                .on(&db)
                .await
        };
        let counts = || {
            [
                t.count_without_waits(find),
                t.count_without_waits(some),
                t.count_without_waits(insert),
            ]
        };
        let before = counts();
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let count = seen.clone();
        t.db.on_statement_when(
            || false,
            move |_| {
                count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            },
        );
        let after = counts();
        assert!(seen.load(std::sync::atomic::Ordering::Relaxed) >= 30);
        for (i, what) in ["find", "list of 50 ids", "insert"].iter().enumerate() {
            let more = after[i].saturating_sub(before[i]);
            t.at_most(&format!("{what}, counted"), more, 1, 1);
        }
    }
}

#[test]
fn the_validations_of_a_base_model_copy_no_value() {
    let body = &"x".repeat(100_000);
    for t in targets("alloc_inherit") {
        let create = |db: Db| async move {
            Special::new()
                .set(Special::body, body.clone())
                .create()
                .on(&db)
                .await
        };
        let kilobytes = t.least(create, |info| info.bytes_total) / 1000;
        t.at_most("kilobytes of an insert of 100", kilobytes, 450, 650);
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
        t.at_most("StatementCache::execute", count, 21, 22);
    }
}

static KEYS: OnceLock<Encryptor> = OnceLock::new();

struct Secret;
impl Scheme for Secret {
    fn encryptor() -> &'static Encryptor {
        KEYS.get_or_init(|| {
            Encryptor::new(
                &serde_json::from_value(serde_json::json!({
                    "primary_key": "primary",
                    "deterministic_key": "deterministic",
                    "key_derivation_salt": "salt",
                }))
                .unwrap(),
            )
            .unwrap()
        })
    }
}

/// The allocations of a call that needs no database.
fn count<T>(call: impl Fn() -> T) -> allocation_counter::AllocationInfo {
    drop(call());
    allocation_counter::measure(|| drop(call()))
}

#[track_caller]
fn at_most(what: &str, count: u64, limit: u64) {
    println!("{what}: {count} allocations");
    assert!(
        count <= limit,
        "{what}: {count} allocations, at most {limit} expected"
    );
}

#[test]
fn an_encrypted_value_is_parsed_once() {
    let clear = "a value of a column that is encrypted";
    let stored = Encrypted::<Secret>::ciphertext_for(clear).unwrap();
    assert_eq!(Encrypted::<Secret>::decrypt_text(&stored).unwrap(), clear);
    let n = count(|| Encrypted::<Secret>::ciphertext_for(clear)).count_total;
    at_most("encrypt", n, 8);
    let n = count(|| Encrypted::<Secret>::decrypt_text(&stored)).count_total;
    at_most("decrypt", n, 21);
}

#[test]
fn a_json_value_is_read_without_a_copy() {
    let bind = Json(vec!["one".to_owned(), "two".to_owned()]).to_bind();
    let n = count(|| Json::<Vec<String>>::from_bind(&bind).unwrap()).count_total;
    at_most("Json::from_bind", n, 3);
}

#[test]
fn a_condition_copies_no_value() {
    let long = "x".repeat(10_000);
    let longer = "y".repeat(10_000);
    let bytes = |c: allocation_counter::AllocationInfo| c.bytes_total;
    // The range the call is given, one copy of its two ends for the binds.
    let n = bytes(count(|| {
        Post::title.in_range(long.clone()..=longer.clone())
    }));
    at_most("bytes of in_range", n, 45_000);
    let n = bytes(count(|| {
        Post::title.eq(long.clone()) & Post::body.eq(long.clone())
    }));
    at_most("bytes of a & b", n, 25_000);
}

#[test]
fn the_values_of_a_statement_are_not_copied_out() {
    let long = "x".repeat(100_000);
    let insert = raw::insert_values("alloc_posts")
        .columns(["body"])
        .row([raw::InsertValue::bound(long)]);
    // One copy, which leaves the statement as it was.
    let n = count(|| insert.to_sql_with_binds(Dialect::Sqlite).unwrap()).bytes_total;
    at_most("bytes of to_sql_with_binds", n, 150_000);
}
