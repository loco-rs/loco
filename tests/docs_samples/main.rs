//! The query samples from the docs, compiled and run.
//!
//! Each test copies a sample from `website/src/content/docs/docs/how-to/*.md` or
//! `skills/loco/*.md` as closely as a test allows, and checks that it does what the
//! page says. When a sample changes, change it here too; when this file stops
//! compiling, the page is wrong.
//!
//! Runs on SQLite. When `ORM_PG_URL` is set, the raw-SQL placeholder test runs on
//! PostgreSQL as well.
#![cfg(loco_db)]
#![allow(clippy::unwrap_used, clippy::expect_used, reason = "test code")]

use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_rs::prelude::*;

#[model(table_name = "doc_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub views: i64,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "doc_tenants")]
pub struct Tenant {
    pub id: Id<Tenant>,
    pub name: String,
}

#[model(table_name = "doc_documents")]
pub struct Document {
    pub id: Id<Document>,
    pub tenant_id: Id<Tenant>,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[cfg(loco_db)]
impl TenantModel for Document {
    type TenantId = Id<Tenant>;
    const TENANT_COLUMN: &'static str = "tenant_id";
}

struct CreateTables;
impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("doc_posts", |t| {
            t.id();
            t.string("title");
            t.bigint("views").default(0);
            t.timestamp("published_at").null();
            t.timestamps();
        });
        s.create_table("doc_tenants", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("doc_documents", |t| {
            t.id();
            t.references("tenant_id", "doc_tenants").foreign_key(true);
            t.string("title");
            t.timestamps();
        });
    }
}

async fn migrated(url: &str) -> Db {
    let db = Db::connect(url).await.expect("connect");
    Migrator::new(&db, Migrations::new().add(1, "create_tables", CreateTables))
        .up()
        .await
        .expect("migrate");
    db
}

async fn sqlite() -> Db {
    migrated("sqlite::memory:").await
}

async fn post(db: &Db, title: &str, views: i64, published: bool) -> Post {
    Post::new()
        .set(Post::title, title)
        .set(Post::views, views)
        .set(Post::published_at, published.then(loco_rs::clock::now))
        .create()
        .on(db)
        .await
        .expect("create post")
}

fn titles(posts: &[Post]) -> Vec<&str> {
    posts.iter().map(|p| p.title.as_str()).collect()
}

/// query-data.md §2: `find_by` returns an `Option`; `.required()` makes `None` an error.
#[tokio::test]
async fn find_by_and_required() {
    let db = sqlite().await;
    post(&db, "hello", 1, true).await;

    let found = Post::find_by(Post::title.eq("hello"))
        .on(&db)
        .await
        .unwrap();
    assert!(found.is_some());

    let missing = Post::find_by(Post::title.eq("nope"))
        .on(&db)
        .await
        .required();
    assert!(matches!(missing, Err(orm::Error::NotFound { .. })));
}

/// query-data.md §3: `|`, several `.filter` calls, `contains`, `gt`, `is_not_null`.
#[tokio::test]
async fn chained_conditions() {
    let db = sqlite().await;
    post(&db, "loco rocks", 20, true).await;
    post(&db, "Loco rolls", 20, true).await;
    post(&db, "loco draft", 20, false).await;
    post(&db, "loco quiet", 5, true).await;
    post(&db, "LOCO loud", 50, true).await;

    let published = Post::filter(Post::title.contains("loco") | Post::title.contains("Loco"))
        .filter(Post::views.gt(10))
        .filter(Post::published_at.is_not_null())
        .order(Post::id)
        .all()
        .on(&db)
        .await
        .unwrap();
    // `contains` is case-sensitive: "LOCO loud" does not match.
    assert_eq!(titles(&published), ["loco rocks", "Loco rolls"]);

    let any = Post::filter(Cond::any_of([Post::views.eq(5), Post::views.eq(50)]))
        .order(Post::id)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&any), ["loco quiet", "LOCO loud"]);

    let all = Post::filter(Cond::all_of([
        Post::views.eq(20),
        Post::published_at.is_null(),
    ]))
    .all()
    .on(&db)
    .await
    .unwrap();
    assert_eq!(titles(&all), ["loco draft"]);
}

/// query-data.md §3 and errors.md §2: escape user input, then `ilike`.
#[tokio::test]
async fn case_insensitive_search_on_user_input() {
    let db = sqlite().await;
    post(&db, "100% Rust", 1, true).await;
    post(&db, "1000 Rust tips", 1, true).await;

    let term = "100%";
    let pattern = format!("%{}%", orm::sanitize_like(term, '!'));
    let found = Post::filter(Post::title.ilike(orm::LikePattern::new(pattern).escape('!')))
        .all()
        .on(&db)
        .await
        .unwrap();
    // The `%` in the input is literal, so "1000 Rust tips" does not match.
    assert_eq!(titles(&found), ["100% Rust"]);

    let found = Post::filter(Post::title.ilike("%rust%"))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(found.len(), 2);
}

#[derive(Default)]
struct SearchParams {
    title: Option<String>,
    min_views: Option<i64>,
}

/// query-data.md §3, paginate.md and errors.md §2: `filter` takes an `Option<Cond>`.
#[tokio::test]
async fn optional_filters() {
    let db = sqlite().await;
    post(&db, "loco a", 1, true).await;
    post(&db, "loco b", 30, true).await;
    post(&db, "other", 30, true).await;

    let run = |params: SearchParams| {
        let db = db.clone();
        async move {
            Post::query()
                .filter(params.title.as_deref().map(|t| Post::title.contains(t)))
                .filter(params.min_views.map(|v| Post::views.ge(v)))
                .order(Post::id)
                .all()
                .on(&db)
                .await
                .unwrap()
        }
    };

    assert_eq!(run(SearchParams::default()).await.len(), 3);
    let only_title = run(SearchParams {
        title: Some("loco".into()),
        ..SearchParams::default()
    })
    .await;
    assert_eq!(titles(&only_title), ["loco a", "loco b"]);
    let both = run(SearchParams {
        title: Some("loco".into()),
        min_views: Some(10),
    })
    .await;
    assert_eq!(titles(&both), ["loco b"]);

    // errors.md §2: `None::<Cond<Post>>` adds no condition at all.
    let everything = Post::query()
        .filter(None::<Cond<Post>>)
        .count()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(everything, 3);
}

/// errors.md §6: a bulk write whose only filter was `None` is still unfiltered.
#[tokio::test]
async fn none_filter_does_not_make_a_bulk_write_filtered() {
    let db = sqlite().await;
    post(&db, "a", 1, true).await;

    let err = Post::query()
        .filter(None::<Cond<Post>>)
        .delete_all()
        .on(&db)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("all_rows"),
        "unexpected error: {err}"
    );
    assert_eq!(
        Post::query().all_rows().delete_all().on(&db).await.unwrap(),
        1
    );
}

/// query-data.md §4 and §5: half-open ranges, `between`, `order` with `.desc()`.
#[tokio::test]
async fn ranges_and_ordering() {
    let db = sqlite().await;
    for (title, views) in [("a", 1), ("b", 5), ("c", 10), ("d", 15)] {
        post(&db, title, views, true).await;
    }

    let half_open = Post::filter(Post::views.ge(5) & Post::views.lt(15))
        .order(Post::id)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&half_open), ["b", "c"]);

    let between = Post::filter(Post::views.between(5, 15))
        .order(Post::views.desc())
        .order(Post::id.desc())
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&between), ["d", "c", "b"]);
}

/// paginate.md: `.paginate(page, page_size, db)`; page 0 reads as page 1.
#[tokio::test]
async fn paginate() {
    let db = sqlite().await;
    for i in 0..5 {
        post(&db, &format!("p{i}"), i, true).await;
    }

    let page = Post::query()
        .order(Post::id)
        .paginate(2, 2)
        .on(&db)
        .await
        .unwrap();
    assert_eq!(titles(&page.items), ["p2", "p3"]);
    assert_eq!((page.page, page.total_items, page.total_pages), (2, 5, 3));

    let first = Post::query()
        .order(Post::id)
        .paginate(0, 2)
        .on(&db)
        .await
        .unwrap();
    assert_eq!(first.page, 1);
    assert_eq!(titles(&first.items), ["p0", "p1"]);

    let titles_only = first.map(|p| p.title);
    assert_eq!(titles_only.items, ["p0", "p1"]);
}

/// errors.md §10: raw SQL uses the dialect's placeholders; `.portable()` writes `?`
/// everywhere.
async fn raw_sql(db: &Db, dialect_placeholders: (&str, &str)) {
    post(db, "raw", 1, true).await;
    let (status, id) = dialect_placeholders;

    let affected = orm::raw::execute(&format!(
        "UPDATE doc_posts SET views = {status} WHERE title = {id}"
    ))
    .bind(7_i64)
    .bind("raw")
    .run()
    .on(db)
    .await
    .unwrap();
    assert_eq!(affected, 1);

    let rows: Vec<(String, i64)> = orm::raw::query("SELECT title, views FROM doc_posts")
        .all()
        .on(db)
        .await
        .unwrap();
    assert_eq!(rows, [("raw".to_string(), 7)]);

    let affected = orm::raw::execute("UPDATE doc_posts SET views = ? WHERE title = ?")
        .portable()
        .bind(8_i64)
        .bind("raw")
        .run()
        .on(db)
        .await
        .unwrap();
    assert_eq!(affected, 1);
    let first: Option<(String, i64)> =
        orm::raw::query("SELECT title, views FROM doc_posts WHERE views = ?")
            .portable()
            .bind(8_i64)
            .first()
            .on(db)
            .await
            .unwrap();
    assert_eq!(first, Some(("raw".to_string(), 8)));
}

#[tokio::test]
async fn raw_sql_on_sqlite() {
    let db = sqlite().await;
    raw_sql(&db, ("?", "?")).await;
}

#[tokio::test]
async fn raw_sql_on_postgres() {
    let Ok(base) = std::env::var("ORM_PG_URL") else {
        eprintln!("skipped: ORM_PG_URL is not set");
        return;
    };
    // A database of its own, dropped afterwards.
    let name = format!("docs_samples_{}", std::process::id());
    let admin = Db::connect(&base).await.expect("admin connection");
    orm::raw::execute(&format!("CREATE DATABASE {name}"))
        .run()
        .on(&admin)
        .await
        .unwrap();
    let url = format!("{}/{name}", base.rsplit_once('/').unwrap().0);
    {
        let db = migrated(&url).await;
        raw_sql(&db, ("$1", "$2")).await;
        db.close().await;
    }
    orm::raw::execute(&format!("DROP DATABASE {name}"))
        .run()
        .on(&admin)
        .await
        .unwrap();
}

/// query-data.md §6 and errors.md §6: bulk update through `change()`.
#[tokio::test]
async fn bulk_update() {
    let db = sqlite().await;
    post(&db, "a", 1, true).await;
    post(&db, "b", 1, false).await;

    let updated = Post::filter(Post::published_at.is_null())
        .change()
        .set(Post::views, 99)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(updated, 1);
    let b = Post::find_by(Post::title.eq("b"))
        .on(&db)
        .await
        .required()
        .unwrap();
    assert_eq!(b.views, 99);
}

/// multi-tenancy.md §4–§6, run as written.
#[cfg(loco_db)]
#[tokio::test]
async fn multi_tenancy() {
    struct Params {
        title: String,
    }

    let db = sqlite().await;
    let ours = Tenant::new()
        .set(Tenant::name, "ours")
        .create()
        .on(&db)
        .await
        .unwrap();
    let theirs = Tenant::new()
        .set(Tenant::name, "theirs")
        .create()
        .on(&db)
        .await
        .unwrap();
    let tenant_id = ours.id;

    // §5: the scope fills in the tenant column.
    let params = Params {
        title: "plan".into(),
    };
    let document = Document::query()
        .in_tenant(tenant_id)
        .create(Document::new().set(Document::title, params.title))
        .on(&db)
        .await
        .unwrap();
    assert_eq!(document.tenant_id, ours.id);

    let other = Document::query()
        .in_tenant(theirs.id)
        .create(Document::new().set(Document::title, "secret"))
        .on(&db)
        .await
        .unwrap();
    assert_eq!(other.tenant_id, theirs.id);

    // §4: reads see only the tenant's rows.
    let documents = Document::query()
        .in_tenant(tenant_id)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(documents.len(), 1);

    let document_id = document.id.into_inner();
    let found = Document::query()
        .in_tenant(tenant_id)
        .find(Id::new(document_id))
        .on(&db)
        .await
        .unwrap();
    assert_eq!(found.title, "plan");

    // Another tenant's id behaves like a missing row.
    let cross = Document::query()
        .in_tenant(tenant_id)
        .find(other.id)
        .on(&db)
        .await;
    assert!(matches!(cross, Err(orm::Error::NotFound { .. })));

    // §6: scoped bulk writes touch only the tenant's rows.
    let params = Params {
        title: "renamed".into(),
    };
    let updated = Document::filter(Document::id.eq(Id::new(document_id)))
        .in_tenant(tenant_id)
        .change()
        .set(Document::title, params.title)
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(updated, 1);

    let cross_update = Document::filter(Document::id.eq(other.id))
        .in_tenant(tenant_id)
        .change()
        .set(Document::title, "hijacked")
        .update_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(cross_update, 0);

    let deleted = Document::filter(Document::id.eq(Id::new(document_id)))
        .in_tenant(tenant_id)
        .delete_all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(deleted, 1);

    let untouched = Document::find(other.id).on(&db).await.unwrap();
    assert_eq!(untouched.title, "secret");
}

/// finding-the-database.md §1: inside a scope (a request, job or task), a statement names no
/// database.
#[tokio::test]
async fn a_scope_supplies_the_database() {
    let db = sqlite().await;
    db.scope(async {
        let post = Post::new()
            .set(Post::title, "Hello")
            .set(Post::views, 0)
            .create()
            .await?;
        let found = Post::find_by(Post::title.eq("Hello")).await?;
        let recent = Post::query().order(Post::id.desc()).limit(10).all().await?;
        let total = Post::count().await?;
        assert_eq!(found.map(|p| p.id), Some(post.id));
        assert_eq!(titles(&recent), ["Hello"]);
        assert_eq!(total, 1);
        Ok::<_, loco_rs::orm::Error>(())
    })
    .await
    .unwrap();
    assert_eq!(Post::count().on(&db).await.unwrap(), 1);
}

/// finding-the-database.md §2: a function that receives a database names it with `.on(db)`.
pub async fn popular_posts(db: &Db) -> orm::Result<i64> {
    Post::filter(Post::views.gt(100)).count().on(db).await
}

#[tokio::test]
async fn a_function_that_takes_a_database_uses_on() {
    let db = sqlite().await;
    post(&db, "big", 500, false).await;
    post(&db, "small", 5, false).await;
    assert_eq!(popular_posts(&db).await.unwrap(), 1);
}

/// finding-the-database.md §2: `.on(&db)` picks the database, inside a scope for another one too.
#[tokio::test]
async fn on_names_the_database() {
    let main = sqlite().await;
    let archive = sqlite().await;
    main.scope(async {
        Post::new()
            .set(Post::title, "old")
            .set(Post::views, 0)
            .create()
            .on(&archive)
            .await
            .unwrap();
        assert_eq!(Post::count().await.unwrap(), 0);
        assert_eq!(Post::count().on(&archive).await.unwrap(), 1);
    })
    .await;
}

/// finding-the-database.md §3: a transaction block scopes the statements inside it; `Err` rolls
/// them back.
#[tokio::test]
async fn a_transaction_block_scopes_its_statements() {
    let db = sqlite().await;
    let res: Result<(), loco_rs::orm::Error> = db
        .scope(transaction(async |_tx| {
            Post::new()
                .set(Post::title, "draft")
                .set(Post::views, 0)
                .create()
                .await?;
            assert_eq!(Post::count().await?, 1);
            Err(loco_rs::orm::Error::Configuration("changed my mind".into()))
        }))
        .await;
    assert!(matches!(res, Err(loco_rs::orm::Error::Configuration(m)) if m == "changed my mind"));
    assert_eq!(Post::count().on(&db).await.unwrap(), 0);
}

/// finding-the-database.md §3: `.on(&db)` inside a transaction on that database joins it.
#[tokio::test]
async fn on_the_same_database_joins_the_open_transaction() {
    let db = sqlite().await;
    let res: Result<(), loco_rs::orm::Error> = db
        .transaction(async |_tx| {
            Post::new()
                .set(Post::title, "draft")
                .set(Post::views, 0)
                .create()
                .on(&db)
                .await?;
            assert_eq!(Post::count().on(&db).await?, 1);
            Err(loco_rs::orm::Error::Configuration("changed my mind".into()))
        })
        .await;
    assert!(matches!(res, Err(loco_rs::orm::Error::Configuration(m)) if m == "changed my mind"));
    assert_eq!(Post::count().on(&db).await.unwrap(), 0);
}

/// finding-the-database.md §4: `loco_rs::spawn` carries the database into the task it starts.
#[tokio::test]
async fn spawn_carries_the_database() {
    let db = sqlite().await;
    post(&db, "Hello", 0, false).await;
    let count = db
        .scope(async { loco_rs::spawn(async { Post::count().await }).await })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(count, 1);
}

/// finding-the-database.md §3: `Ok` commits the block; its statements ran in the transaction.
#[tokio::test]
async fn a_transaction_block_commits_on_ok() {
    let db = sqlite().await;
    let post = db
        .scope(transaction(async |_tx| {
            let post = Post::new()
                .set(Post::title, "Hello")
                .set(Post::views, 0)
                .create()
                .await?;
            Post::filter(Post::id.eq(post.id))
                .change()
                .set(Post::views, Post::views + 1)
                .update_all()
                .await?;
            Ok::<_, orm::Error>(post)
        }))
        .await
        .unwrap();
    assert_eq!(Post::find(post.id).on(&db).await.unwrap().views, 1);
}

/// transactions-locking.md: a block that is retried when the database aborts it for a deadlock.
async fn swap_titles(db: &Db, a: Id<Post>, b: Id<Post>) -> orm::Result<()> {
    use loco_rs::orm::{Retry, TxOptions};
    use std::time::Duration;

    let retry = Retry::times(3).backoff(Duration::from_millis(5), Duration::from_millis(20));
    db.transaction_with(TxOptions::new().retry(retry), async |_tx| {
        let first = Post::filter(Post::id.eq(a)).lock().one().await?;
        let second = Post::filter(Post::id.eq(b)).lock().one().await?;
        let title = first.title.clone();
        first
            .change()
            .set(Post::title, second.title.clone())
            .update()
            .await?;
        second.change().set(Post::title, title).update().await?;
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_retried_block_swaps_two_titles() {
    let db = sqlite().await;
    let a = post(&db, "a", 0, false).await;
    let b = post(&db, "b", 0, false).await;
    swap_titles(&db, a.id, b.id).await.unwrap();
    assert_eq!(Post::find(a.id).on(&db).await.unwrap().title, "b");
    assert_eq!(Post::find(b.id).on(&db).await.unwrap().title, "a");
}

/// finding-the-database.md §4: fire-and-forget work keeps the caller's database.
#[tokio::test]
async fn a_spawned_task_updates_the_callers_database() {
    let db = sqlite().await;
    let id = post(&db, "Hello", 0, false).await.id;
    db.scope(async move {
        loco_rs::spawn(async move {
            let bumped = Post::filter(Post::id.eq(id))
                .change()
                .set(Post::views, Post::views + 1)
                .update_all()
                .await;
            if let Err(err) = bumped {
                tracing::warn!(%err, "could not count the view");
            }
        })
        .await
        .unwrap();
    })
    .await;
    assert_eq!(Post::find(id).on(&db).await.unwrap().views, 1);
}

/// finding-the-database.md §5: with two databases, each statement says which.
#[tokio::test]
async fn two_databases_each_named() {
    let a = sqlite().await;
    let b = sqlite().await;
    post(&a, "in a", 0, false).await;
    let check = async {
        assert_eq!(Post::count().on(&a).await?, 1);
        b.scope(async {
            assert_eq!(Post::count().await?, 0); // in `b`
            Ok::<_, orm::Error>(())
        })
        .await?;
        Ok::<_, orm::Error>(())
    };
    check.await.unwrap();
}

/// model-and-migration.md, doctrine.md: finders and transitions on the model
/// run on the database in scope.
impl Post {
    pub async fn find_by_title(title: &str) -> orm::Result<Option<Self>> {
        Self::find_by(Self::title.eq(title)).await
    }

    pub async fn publish(self) -> orm::Result<Self> {
        self.change()
            .set(Post::published_at, Some(loco_rs::clock::now()))
            .update()
            .await
    }
}

#[tokio::test]
async fn a_model_transition_uses_the_database_in_scope() {
    let db = sqlite().await;
    post(&db, "Draft", 0, false).await;
    db.scope(async {
        let draft = Post::find_by_title("Draft").await?.unwrap();
        assert!(draft.publish().await?.published_at.is_some());
        Ok::<_, loco_rs::orm::Error>(())
    })
    .await
    .unwrap();
}

/// add-worker.md, background-job.md: a job takes a record, or plain values in `Json`.
pub struct AnnouncePostJob;

impl Job for AnnouncePostJob {
    type Args = Post;

    async fn perform(_ctx: &AppContext, post: Post) -> Result<()> {
        tracing::info!(title = post.title, "announcing");
        Ok(())
    }
}

pub struct ResizeJob;

#[derive(Debug, serde::Deserialize, serde::Serialize)]
pub struct ResizeArgs {
    pub upload_id: i64,
    pub width: u32,
}

impl Job for ResizeJob {
    type Args = Json<ResizeArgs>;

    async fn perform(_ctx: &AppContext, Json(args): Json<ResizeArgs>) -> Result<()> {
        tracing::info!(upload_id = args.upload_id, width = args.width, "resizing");
        Ok(())
    }
}

pub async fn enqueue(ctx: &AppContext, post: &Post) -> Result<()> {
    AnnouncePostJob::perform_later(ctx, post).await?;
    ResizeJob::perform_later(
        ctx,
        &Json(ResizeArgs {
            upload_id: 1,
            width: 640,
        }),
    )
    .await?;
    Ok(())
}

// how-to/see-what-a-request-did.md and skills/loco/recipes/observability.md

struct Counting(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

impl loco_rs::error_reporter::ErrorSink for Counting {
    fn name(&self) -> &'static str {
        "counting"
    }

    fn report(&self, report: &loco_rs::error_reporter::ErrorReport) {
        self.0.lock().unwrap().push(report.message.clone());
    }
}

#[test]
fn a_registered_sink_receives_a_report_when_it_is_named() {
    let errors = loco_rs::error_reporter::ErrorReporter::new(vec!["counting".to_string()]);
    let seen = std::sync::Arc::default();
    errors.register(Counting(std::sync::Arc::clone(&seen)));

    let err = Error::string("card declined");
    errors.report(&err, loco_rs::context!(post_id = 7));

    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[cfg(feature = "testing")]
mod attachments {
    use loco_rs::{attachments::Upload, prelude::*};

    #[model(crate = loco_rs::orm, table_name = "doc_members", timestamps)]
    #[has_one_attached(avatar)]
    #[has_many_attached(photos)]
    pub struct Member {
        pub id: Id<Member>,
        pub name: String,
        pub created_at: Timestamp,
        pub updated_at: Timestamp,
    }

    // Compiled, not run: attaching needs a booted app's storage.
    #[allow(dead_code)]
    async fn attach(ctx: &AppContext, member: &Member, bytes: Vec<u8>) -> Result<()> {
        member.avatar().attach(Upload::new("me.png", bytes)).await?;
        if member.avatar().attached().await? {
            let _src = member.avatar().url(ctx)?;
        }
        for photo in member.photos().blobs().await? {
            let _href = photo.url(ctx)?;
        }
        member.avatar().purge().await?;
        Ok(())
    }

    #[allow(dead_code)]
    pub async fn avatar(
        Path(id): Path<Id<Member>>,
        mut form: axum::extract::Multipart,
    ) -> Result<Response> {
        let member = Member::find(id).await?;
        while let Some(field) = form
            .next_field()
            .await
            .map_err(|e| Error::BadRequest(e.body_text()))?
        {
            if field.name() == Some("avatar") {
                member
                    .avatar()
                    .attach(Upload::from_field(field).await?)
                    .await?;
            }
        }
        format::empty()
    }

    #[allow(dead_code)]
    pub fn draw(routes: &mut RouteSet) {
        loco_rs::attachments::routes(routes);
        routes.scope("/", |signed_in| {
            signed_in.layer(RequireAuthentication);
            loco_rs::attachments::direct_upload_routes(signed_in);
        });
    }
}
