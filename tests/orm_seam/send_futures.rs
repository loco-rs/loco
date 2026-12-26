//! Every method that takes an async block or answers a stream, used where the future must be
//! `Send`: a routed handler, `Job::perform`, `Task::run` and `loco_rs::spawn`.
//!
//! Compiling is most of the test; each use also runs, on every database.

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex,
};

use loco_rs::jobs::{Job, Jobs, Json as JobJson};
use loco_rs::orm::{self, Retry, TxOptions};
use loco_rs::task::{Task, TaskInfo, Vars};

use super::*;

/// The `touch_up` of the guide on transactions and locking: borrows its arguments.
async fn touch_up(db: &Db, id: Id<Note>) -> orm::Result<()> {
    db.transaction_with(TxOptions::new().immediate(), async |_tx| {
        let note = Note::find(id).await?;
        note.change()
            .set(Note::title, "Edited".to_string())
            .update()
            .await?;
        Ok(())
    })
    .await
}

/// Each `name: |ctx| { .. }` as a handler, a job, a task and a spawned task.
macro_rules! in_every_place {
    ($($name:ident: |$ctx:ident| $body:block)*) => {
        $(mod $name {
            use super::*;

            pub(super) async fn handler(State(ctx): State<AppContext>) -> Result<Response> {
                let $ctx = &ctx;
                $body
                Ok(StatusCode::NO_CONTENT.into_response())
            }

            pub(super) struct InJob;
            impl Job for InJob {
                type Args = JobJson<()>;

                fn job_name() -> &'static str {
                    stringify!($name)
                }

                async fn perform($ctx: &AppContext, _args: Self::Args) -> Result<()> {
                    $body
                    Ok(())
                }
            }

            pub(super) struct InTask;
            impl Task for InTask {
                fn task(&self) -> TaskInfo {
                    TaskInfo {
                        name: stringify!($name).to_string(),
                        detail: String::new(),
                    }
                }

                async fn run(&self, $ctx: &AppContext, _vars: &Vars) -> Result<()> {
                    $body
                    Ok(())
                }
            }

            pub(super) fn spawned(ctx: AppContext) -> tokio::task::JoinHandle<Result<()>> {
                loco_rs::spawn(async move {
                    let $ctx = &ctx;
                    $body
                    Ok(())
                })
            }
        })*

        fn draw(routes: &mut RouteSet) {
            $(routes.get(concat!("/", stringify!($name)), $name::handler);)*
        }

        fn register_jobs(jobs: &mut Jobs) {
            $(jobs.register::<$name::InJob>();)*
        }

        fn register_tasks(tasks: &mut Tasks) {
            $(tasks.register($name::InTask);)*
        }

        /// Runs every body in each of the four places, over three notes put back before each.
        /// The handler is last: its error is only a status.
        async fn run_all(app: &loco_rs::testing::prelude::TestApp) {
            $({
                let name = stringify!($name);
                refill(&app.ctx).await;
                $name::InJob::perform_later(&app.ctx, &JobJson(()))
                    .await
                    .unwrap_or_else(|e| panic!("{name} in a job: {e}"));
                refill(&app.ctx).await;
                app.run_task(name, &[])
                    .await
                    .unwrap_or_else(|e| panic!("{name} in a task: {e}"));
                refill(&app.ctx).await;
                app.scope(async { $name::spawned(app.ctx.clone()).await })
                    .await
                    .expect("join")
                    .unwrap_or_else(|e| panic!("{name} spawned: {e}"));
                refill(&app.ctx).await;
                let res = app.request.get(concat!("/", stringify!($name))).await;
                assert_eq!(res.status_code(), StatusCode::NO_CONTENT, "{name} in a handler");
            })*
        }
    };
}

struct SendApp;

impl Hooks for SendApp {
    fn app_name() -> &'static str {
        "orm_seam_send"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    fn routes(routes: &mut RouteSet) {
        draw(routes);
    }

    fn tasks(tasks: &mut Tasks) {
        register_tasks(tasks);
    }

    fn jobs(jobs: &mut Jobs) {
        register_jobs(jobs);
    }

    fn migrations() -> Migrations {
        SeamApp::migrations().add(20_240_101_000_003, "create_replies", CreateReplies)
    }

    async fn truncate(ctx: &AppContext) -> Result<()> {
        SeamApp::truncate(ctx).await
    }

    async fn seed(_ctx: &AppContext, _path: &FsPath) -> Result<()> {
        Ok(())
    }
}

#[model(table_name = "send_replies")]
#[belongs_to(note: Note)]
pub struct Reply {
    pub id: Id<Reply>,
    pub note_id: Id<Note>,
    pub body: String,
}

pub struct CreateReplies;
impl Change for CreateReplies {
    fn change(&self, s: &mut Schema) {
        s.create_table("send_replies", |t| {
            t.id();
            t.bigint("note_id");
            t.string("body");
        });
    }
}

async fn refill(ctx: &AppContext) {
    Note::query()
        .all_rows()
        .delete_all()
        .on(&ctx.db)
        .await
        .unwrap();
    for i in 1..=3 {
        Note::new()
            .set(Note::slug, format!("n{i}"))
            .set(Note::title, format!("Note {i}"))
            .create()
            .on(&ctx.db)
            .await
            .unwrap();
    }
}

/// Work a block awaits with `?`, on the database in scope.
async fn reindex(note: &Note) -> orm::Result<()> {
    Note::find(note.id).await?;
    Ok(())
}

async fn first_note() -> Result<Note> {
    Note::query()
        .order(Note::id)
        .first()
        .await?
        .ok_or(Error::NotFound)
}

in_every_place! {
    find_each: |_ctx| {
        let n = Note::query()
            .find_each(async |note: Note| {
                reindex(&note).await?;
                Ok(())
            })
            .await?;
        assert_eq!(n, 3);
    }

    find_each_on: |ctx| {
        let n = Note::query()
            .find_each(async |note: Note| {
                reindex(&note).await?;
                Ok(())
            })
            .on(&ctx.db)
            .await?;
        assert_eq!(n, 3);
    }

    find_each_borrowing: |ctx| {
        let slugs = Mutex::new(Vec::new());
        let suffix = String::from("!");
        Note::query()
            .find_each(async |note: Note| {
                let found = Note::find(note.id).await?;
                slugs.lock().unwrap().push(format!("{}{suffix}", found.slug));
                Ok(())
            })
            .on(&ctx.db)
            .await?;
        assert_eq!(slugs.into_inner().unwrap(), ["n1!", "n2!", "n3!"]);
    }

    find_in_batches: |_ctx| {
        let mut sizes = Vec::new();
        let n = Note::query()
            .find_in_batches(|notes: Vec<Note>| {
                sizes.push(notes.len());
                async move {
                    for note in &notes {
                        reindex(note).await?;
                    }
                    Ok(())
                }
            })
            .await?;
        assert_eq!((n, sizes), (1, vec![3]));
    }

    find_in_batches_on: |ctx| {
        let total = AtomicUsize::new(0);
        Note::query()
            .find_in_batches(async |notes: Vec<Note>| {
                total.fetch_add(notes.len(), Ordering::Relaxed);
                Ok(())
            })
            .on(&ctx.db)
            .await?;
        assert_eq!(total.into_inner(), 3);
    }

    in_batches: |ctx| {
        let seen = AtomicUsize::new(0);
        let n = Note::query().batch_size(2).in_batches()
            .each(async |batch| {
                seen.fetch_add(batch.all().await?.len(), Ordering::Relaxed);
                Ok(())
            })
            .await?;
        assert_eq!((n, seen.into_inner()), (2, 3));
        let rows = AtomicUsize::new(0);
        Note::query().batch_size(2).in_batches()
            .each_record(async |note: Note| {
                Note::find(note.id).await?;
                rows.fetch_add(1, Ordering::Relaxed);
                Ok(())
            })
            .on(&ctx.db)
            .await?;
        assert_eq!(rows.into_inner(), 3);
    }

    in_batches_collected: |ctx| {
        assert_eq!(Note::query().batch_size(2).in_batches().all().await?.len(), 2);
        assert_eq!(Note::query().batch_size(2).in_batches().first_n(1).on(&ctx.db).await?.len(), 1);
        assert!(Note::query().in_batches().first().await?.is_some());
    }

    in_batches_writes: |ctx| {
        let walk = || Note::query().batch_size(2).in_batches();
        assert_eq!(walk().update_all(|c| c.set(Note::title, "batched")).await?, 3);
        assert_eq!(walk().touch_all(None).on(&ctx.db).await?, 3);
        assert_eq!(Note::query().filter(Note::slug.eq("n1")).in_batches().destroy_all().await?, 1);
        assert_eq!(walk().delete_all().on(&ctx.db).await?, 2);
    }

    stream: |ctx| {
        let mut stream = Note::query().stream().on(&ctx.db).await?;
        let mut n = 0;
        while let Some(note) = stream.next().await? {
            n += note.slug.len();
        }
        assert_eq!(n, 6);
        let seen = AtomicUsize::new(0);
        let stream = Note::query().stream().await?;
        stream
            .each(async |note| {
                reindex(&note).await?;
                seen.fetch_add(note.slug.len(), Ordering::Relaxed);
                Ok(())
            })
            .await?;
        assert_eq!(seen.into_inner(), 6);
    }

    free_transaction: |_ctx| {
        let mut n = 0;
        orm::transaction(async |tx| {
            n += Note::query().count().await?;
            n += Note::query().count().on(tx).await?;
            tx.transaction(async |inner| {
                n += Note::query().count().on(inner).await?;
                Ok::<_, Error>(())
            })
            .await?;
            tx.transaction_with(TxOptions::new(), async |_| {
                first_note().await?;
                Ok::<_, Error>(())
            })
            .await?;
            Ok::<_, Error>(())
        })
        .await?;
        assert_eq!(n, 9);
    }

    current_transaction: |_ctx| {
        let current = orm::Current::get()?;
        let n = current
            .transaction(async |_| Ok::<_, Error>(Note::query().count().await?))
            .await?;
        let m = current
            .transaction_with(TxOptions::new(), async |_| Note::query().count().await)
            .await?;
        assert_eq!((n, m), (3, 3));
    }

    db_transaction: |ctx| {
        let mut n = 0;
        ctx.db
            .transaction(async |tx| {
                n += Note::query().count().await?;
                tx.transaction(async |sp| {
                    n += Note::query().count().on(sp).await?;
                    sp.transaction(async |deeper| {
                        n += Note::query().count().on(deeper).await?;
                        Ok::<_, Error>(())
                    })
                    .await?;
                    sp.transaction_with(TxOptions::new(), async |_| {
                        first_note().await?;
                        Ok::<_, Error>(())
                    })
                    .await
                })
                .await?;
                tx.transaction_with(TxOptions::new(), async |_| {
                    first_note().await?;
                    Ok::<_, Error>(())
                })
                .await
            })
            .await?;
        assert_eq!(n, 9);
        let n = ctx
            .db
            .transaction_with(TxOptions::new().retry(Retry::times(2)), async |_| {
                Note::query().count().await
            })
            .await?;
        assert_eq!(n, 3);
    }

    find_each_in_a_transaction: |ctx| {
        let n = AtomicUsize::new(0);
        ctx.db
            .transaction(async |_| {
                Note::query()
                    .find_each(async |note: Note| {
                        note.change().set(Note::title, "seen").update().await?;
                        n.fetch_add(1, Ordering::Relaxed);
                        Ok(())
                    })
                    .await?;
                Ok::<_, Error>(())
            })
            .await?;
        assert_eq!(n.into_inner(), 3);
    }

    with_lock: |ctx| {
        let note = first_note().await?;
        let title = note
            .with_lock(async |_tx, locked| {
                let saved = locked.change().set(Note::title, "locked").update().await?;
                Ok::<_, Error>(saved.title)
            })
            .on(&ctx.db)
            .await?;
        assert_eq!(title, "locked");
        ctx.db
            .with_lock(&note, TxOptions::new(), async |tx, locked: Note| {
                tx.with_lock(&locked, TxOptions::new(), async |sp, again: Note| {
                    sp.with_lock(&again, TxOptions::new(), async |_, deepest: Note| {
                        reindex(&deepest).await
                    })
                    .await
                })
                .await
            })
            .await?;
    }

    current_with_lock: |_ctx| {
        let note = first_note().await?;
        orm::Current::get()?
            .with_lock(&note, TxOptions::new(), async |_, locked: Note| {
                reindex(&locked).await
            })
            .await?;
    }

    query_cache: |ctx| {
        use loco_rs::orm::Executor as _;
        let n = ctx
            .db
            .cached(async |cache| {
                let a = Note::query().count().await?;
                let b = cache
                    .cached(async |c| Note::query().count().on(c).await)
                    .await?;
                let c = cache.uncached(async |_| Note::query().count().await).await?;
                let d = cache
                    .uncached_clean(async |_| Note::query().count().await)
                    .await?;
                Ok::<_, Error>(a + b + c + d)
            })
            .await?;
        assert_eq!(n, 12);
    }

    connections: |ctx| {
        ctx.db
            .with_executor(async || {
                first_note().await?;
                Ok::<_, Error>(())
            })
            .await?;
        let retried = ctx
            .db
            .with_raw_connection(None, || async { Note::query().count().await })
            .await?;
        assert_eq!(retried, 3);
    }

    integrity: |ctx| {
        orm::integrity::disable_referential_integrity(&ctx.db, async || {
            Note::query().count().await
        })
        .await?;
    }

    query_cache_in_a_transaction: |ctx| {
        use loco_rs::orm::Executor as _;
        let word = String::from("n1");
        let n = ctx
            .db
            .cached(async |cache| {
                cache
                    .transaction(async |tx| {
                        let a = Note::query().count().on(tx).await?;
                        let b = tx
                            .uncached(async |_| {
                                Note::query().filter(Note::slug.eq(word.as_str())).count().await
                            })
                            .await?;
                        Ok::<_, Error>(a + b)
                    })
                    .await
            })
            .await?;
        assert_eq!(n, 4);
        let n = ctx
            .db
            .transaction(async |tx| {
                tx.cached(async |cache| {
                    cache.uncached(async |c| Note::query().count().on(c).await).await
                })
                .await
            })
            .await?;
        assert_eq!(n, 3);
    }

    retried_transactions: |ctx| {
        let slug = String::from("n1");
        let options = || TxOptions::new().retry(Retry::times(2));
        let titled = async |_: &orm::Transaction<'_>| {
            Note::query().filter(Note::slug.eq(slug.as_str())).count().on(&ctx.db).await
        };
        assert_eq!(ctx.db.transaction_with(options(), titled).await?, 1);
        let n = orm::Current::get()?
            .transaction_with(options(), async |tx| {
                Note::query().filter(Note::slug.eq(slug.as_str())).count().on(tx).await
            })
            .await?;
        assert_eq!(n, 1);
    }

    transactions_with_options: |ctx| {
        let id = Note::find_by(Note::slug.eq("n1")).await?.expect("n1").id;
        touch_up(&ctx.db, id).await?;
        assert_eq!(Note::find(id).await?.title, "Edited");
        let db = ctx.db.clone();
        db.transaction_with(TxOptions::new().immediate(), async |_tx| {
            Note::find(id).await?;
            Ok::<_, orm::Error>(())
        })
        .await?;
        db.transaction_with(TxOptions::new().immediate(), |_tx: &orm::Transaction<'_>| async move {
            Note::find(id).await?;
            Ok::<_, orm::Error>(())
        })
        .await?;
    }

    one_connection: |ctx| {
        let slug = String::from("n1");
        let conn = ctx.db.acquire().await?;
        let n = conn
            .transaction(async |c| {
                Note::query().filter(Note::slug.eq(slug.as_str())).count().on(c).await
            })
            .await?;
        assert!(n <= 1);
        drop(conn);
        orm::integrity::disable_referential_integrity_pinned(&ctx.db, async |c| {
            Note::query().filter(Note::slug.eq(slug.as_str())).count().on(c).await
        })
        .await?;
        let pool = ctx.db.connection_pool();
        pool.with_connection(async |_| Note::query().filter(Note::slug.eq(slug.as_str())).count().await)
            .await??;
        pool.with_connection_preventing_permanent(async |_| {
            Note::query().filter(Note::slug.eq(slug.as_str())).count().await
        })
        .await??;
    }

    roles: |ctx| {
        use loco_rs::orm::{Base, Registry, Resolver, Role, Scope, Session, ShardKey};
        const APP: Base = Base("primary");
        let slug = String::from("n1");
        let registry = Registry::new().connect(APP, ShardKey::DEFAULT, ctx.db.clone());
        let writing = registry.route(APP, &Scope::new().role(Role::Writing))?;
        let n = writing
            .transaction(async |tx| {
                Note::query().filter(Note::slug.eq(slug.as_str())).count().on(tx).await
            })
            .await?;
        assert_eq!(n, 1);
        let mut resolver = Resolver::new(Session::new(None::<i64>));
        let n = resolver
            .write(loco_rs::clock::now(), async |scope: Scope| {
                let routed = registry.route(APP, &scope)?;
                Note::query().filter(Note::slug.eq(slug.as_str())).count().on(&routed).await
            })
            .await?;
        assert_eq!(n, 1);
    }

    advisory_lock: |ctx| {
        let slug = String::from("n1");
        orm::migrate::Migrator::new(&ctx.db, orm::migrate::Migrations::new())
            .with_advisory_lock(async |_| {
                Note::query().filter(Note::slug.eq(slug.as_str())).count().await
            })
            .await?;
    }

    scopes: |ctx| {
        let slug = String::from("n1");
        let one = async || Note::query().filter(Note::slug.eq(slug.as_str())).count().await;
        assert_eq!(ctx.db.scope(one()).await?, 1);
        assert_eq!(ctx.db.scope_with(&one).await?, 1);
    }

    record_writes: |ctx| {
        let title = String::from("changed");
        let rows = Note::query().update(|c| c.set(Note::title, title.as_str())).await?;
        assert_eq!(rows.len(), 3);
        let rows = Note::query()
            .try_update(|c| c.set(Note::title, title.as_str()))
            .on(&ctx.db)
            .await?;
        assert_eq!(rows.len(), 3);
        let (made, new) = Note::query()
            .filter(Note::slug.eq("n9"))
            .first_or_create_with(|| {
                Note::new().set(Note::slug, "n9").set(Note::title, title.as_str())
            })
            .await?;
        assert!(new && made.title == title);
    }

    preloads: |ctx| {
        let note = first_note().await?;
        Reply::new()
            .set(Reply::note_id, note.id)
            .set(Reply::body, "hello")
            .create()
            .await?;
        let word = String::from("hello");
        let replies = Reply::query()
            .filter(Reply::body.eq(word.as_str()))
            .preload(Reply::note)
            .all()
            .await?;
        assert_eq!(replies.len(), 1);
        let seen = AtomicUsize::new(0);
        Reply::query()
            .preload(Reply::note)
            .find_each(async |reply| {
                reindex(reply.note()).await?;
                seen.fetch_add(1, Ordering::Relaxed);
                Ok(())
            })
            .on(&ctx.db)
            .await?;
        assert_eq!(seen.into_inner(), 1);
        Reply::query().all_rows().delete_all().await?;
    }

    cache: |ctx| {
        use std::time::Duration;
        ctx.cache.clear().await?;
        let count = || async { Ok::<_, Error>(Note::query().count().await?) };
        let n = ctx.cache.get_or_insert("a", count()).await?;
        let m = ctx
            .cache
            .get_or_insert_with_expiry("b", Duration::from_secs(5), count())
            .await?;
        let fresh = loco_rs::cache::Refresh::fresh(Duration::from_secs(5));
        let o = ctx.cache.get_or_refresh("c", fresh, count).await?;
        let p = ctx
            .cache
            .with_lock("d", Duration::from_secs(5), count)
            .await?;
        assert_eq!((n, m, o, p), (3, 3, 3, Some(3)));
    }
}

#[tokio::test]
async fn async_blocks_are_accepted_wherever_the_future_must_be_send() {
    on_each_dialect(|test_db| async move {
        // Not in a test's transaction: `loco_rs::spawn` takes the pool, not the transaction.
        let app =
            super::seam_test::<SendApp>(&test_db, loco_rs::config::WorkerMode::ForegroundBlocking)
                .isolated()
                .await
                .expect("boot");
        run_all(&app).await;
        drop(app);
        test_db.drop_db().await;
    })
    .await;
}
