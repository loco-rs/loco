//! A job, a task and the callbacks of a transaction run on their own app's database, whatever
//! database the code that started them was using.

use std::time::Duration;

use loco_rs::config::WorkerMode;
use loco_rs::jobs::{Job, Json as JobJson};
use loco_rs::testing::prelude::TestApp;

use super::*;

const MODES: [WorkerMode; 3] = [
    WorkerMode::ForegroundBlocking,
    WorkerMode::BackgroundAsync,
    WorkerMode::BackgroundQueue,
];

/// Two apps, each with a database of its own; `isolated` ones commit what they write.
///
/// The test harness queues every job, so the mode is set once it has booted.
async fn two_apps(dbs: [&TestDb; 2], mode: &WorkerMode, isolated: bool) -> [TestApp; 2] {
    let boot = async |db: &TestDb| {
        let test = seam_test::<SeamApp>(db, WorkerMode::BackgroundQueue);
        let test = if isolated { test.isolated() } else { test };
        let mut app = test.await.expect("boot");
        app.ctx.config.workers.mode = mode.clone();
        app
    };
    [boot(dbs[0]).await, boot(dbs[1]).await]
}

async fn slugs(app: &TestApp) -> Vec<String> {
    let notes = Note::query().order(Note::id).all().on(&app.ctx.db).await;
    notes.unwrap().into_iter().map(|n| n.slug).collect()
}

/// The notes of `[a, b]` once there are `n` between them: work in the background takes a while.
async fn settled(apps: &[TestApp; 2], n: usize) -> [Vec<String>; 2] {
    for _ in 0..200 {
        let seen = [slugs(&apps[0]).await, slugs(&apps[1]).await];
        if seen[0].len() + seen[1].len() >= n {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{n} notes were never written");
}

#[tokio::test]
async fn a_job_runs_on_its_own_apps_database_in_every_mode() {
    for (mode, isolated) in MODES.iter().flat_map(|m| [(m, true), (m, false)]) {
        on_each_dialect_pair(|a, b| async move {
            let apps = two_apps([&a, &b], mode, isolated).await;
            let enqueue = |slug: &'static str| {
                let ctx = &apps[0].ctx;
                async move { MakeNoteJob::perform_later(ctx, &JobJson(slug.to_string())).await }
            };
            enqueue("no_scope").await.unwrap();
            settle_queue(&apps, mode).await;
            settled(&apps, 1).await;
            apps[1].scope(enqueue("other_scope")).await.unwrap();
            settle_queue(&apps, mode).await;
            settled(&apps, 2).await;
            apps[1]
                .ctx
                .db
                .transaction(async |_| enqueue("other_block").await)
                .await
                .unwrap();
            settle_queue(&apps, mode).await;
            let [in_a, in_b] = settled(&apps, 3).await;
            assert_eq!(
                in_a,
                ["no_scope", "other_scope", "other_block"],
                "{mode:?} {isolated}"
            );
            assert!(in_b.is_empty(), "{mode:?} {isolated}: {in_b:?}");
            drop(apps);
            a.drop_db().await;
            b.drop_db().await;
        })
        .await;
    }
}

/// Under `BackgroundQueue` a test runs the queue itself.
async fn settle_queue(apps: &[TestApp; 2], mode: &WorkerMode) {
    if *mode == WorkerMode::BackgroundQueue {
        apps[0].perform_enqueued_jobs().await.unwrap();
    }
}

struct RenameNoteJob;

impl Job for RenameNoteJob {
    type Args = JobJson<Id<Note>>;

    async fn perform(_ctx: &AppContext, JobJson(id): JobJson<Id<Note>>) -> Result<()> {
        let note = Note::find(id).await?;
        note.change().set(Note::title, "renamed").update().await?;
        Ok(())
    }
}

#[tokio::test]
async fn an_inline_job_joins_the_open_block_of_its_own_database() {
    on_each_dialect(|test_db| async move {
        let mut app = seam_test::<SeamApp>(&test_db, WorkerMode::BackgroundQueue)
            .isolated()
            .await
            .expect("boot");
        app.ctx.config.workers.mode = WorkerMode::ForegroundBlocking;
        let ctx = &app.ctx;
        // The row is not committed: only the block itself sees it, and the job runs in it.
        let undone = ctx
            .db
            .transaction(async |_| {
                let note = Note::new()
                    .set(Note::slug, "open")
                    .set(Note::title, "Open")
                    .create()
                    .await?;
                RenameNoteJob::perform_later(ctx, &JobJson(note.id)).await?;
                assert_eq!(Note::find(note.id).await?.title, "renamed");
                Err::<(), _>(Error::string("undo"))
            })
            .await;
        assert!(undone.is_err());
        assert!(slugs(&app).await.is_empty());
        drop(app);
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn a_task_runs_on_its_own_apps_database() {
    on_each_dialect_pair(|a, b| async move {
        let apps = two_apps([&a, &b], &WorkerMode::ForegroundBlocking, true).await;
        let mut tasks = Tasks::default();
        SeamApp::tasks(&mut tasks);
        let vars = |slug: &str| {
            loco_rs::task::Vars::from_cli_args(vec![("slug".to_string(), slug.to_string())])
        };
        let ctx = &apps[0].ctx;
        tasks
            .run(ctx, "make_note", &vars("no_scope"))
            .await
            .unwrap();
        apps[1]
            .scope(async { tasks.run(ctx, "make_note", &vars("other_scope")).await })
            .await
            .unwrap();
        assert_eq!(slugs(&apps[0]).await, ["no_scope", "other_scope"]);
        assert!(slugs(&apps[1]).await.is_empty());
        drop(apps);
        a.drop_db().await;
        b.drop_db().await;
    })
    .await;
}

/// A migrated database, opened without a test's transaction around it.
async fn migrated(test_db: &TestDb) -> Db {
    let db = Db::connect(&test_db.uri).await.unwrap();
    db::migrate::<SeamApp>(&db).await.unwrap();
    db
}

/// What a transaction's callback finds in scope: a note spawned from it lands there.
fn note_from_a_callback(slug: &'static str) {
    drop(loco_rs::spawn(async move {
        Note::new()
            .set(Note::slug, slug)
            .set(Note::title, slug)
            .create()
            .await
            .unwrap();
    }));
}

#[tokio::test]
async fn the_callbacks_of_a_transaction_run_on_its_database() {
    on_each_dialect_pair(|a, b| async move {
        // Real transactions, not the one a test is given: it is never committed.
        let [a_db, b_db] = [migrated(&a).await, migrated(&b).await];
        let count = async |db: &Db| Note::query().count().on(db).await.unwrap();
        a_db.scope(async {
            b_db.transaction(async |tx| {
                tx.after_commit(|| note_from_a_callback("committed"));
                Note::query().count().await
            })
            .await
            .unwrap();
            let undone = b_db
                .transaction(async |tx| {
                    tx.after_rollback(|| note_from_a_callback("rolled_back"));
                    Note::query().count().await?;
                    Err::<(), _>(loco_orm::Error::Configuration("undo".into()))
                })
                .await;
            assert!(undone.is_err());
        })
        .await;
        for _ in 0..200 {
            if count(&a_db).await + count(&b_db).await == 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!((count(&a_db).await, count(&b_db).await), (0, 2));
        a_db.close().await;
        b_db.close().await;
        a.drop_db().await;
        b.drop_db().await;
    })
    .await;
}
