//! `activerecord/test/activejob/destroy_association_async_test.rb`: `dependent: :destroy_async`.
//!
//! `perform_enqueued_jobs` is a queue the test drains by hand: the pool's `AsyncDestroyer` keeps the
//! jobs, and [`Queue::perform`] runs them. The rows whose association loco-orm cannot destroy by a job
//! stop at a counted gap (`research/orm-eval/state/gaps/activejob.md`).
#![allow(non_snake_case)]

use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::{AsyncDestroyer, DestroyJob};
use loco_orm_conformance::ar::aj::*;
use loco_orm_conformance::prelude::*;

use crate::common::gap;

/// The jobs waiting to run.
#[derive(Default)]
struct Queue(Mutex<Vec<DestroyJob>>);

impl AsyncDestroyer for Queue {
    fn enqueue(&self, job: DestroyJob) -> loco_orm::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(job);
        Ok(())
    }
}

impl Queue {
    fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }

    /// `perform_enqueued_jobs`.
    async fn perform(&self, db: &Db) {
        let jobs = std::mem::take(&mut *self.0.lock().unwrap());
        for job in jobs {
            job.run(db).await.unwrap();
        }
    }
}

/// A test database with nothing in it, and a pool on it whose jobs wait in the queue.
async fn open() -> (Cx, Db, Arc<Queue>) {
    let cx = Cx::isolated_file(&[]).await;
    let queue = Arc::new(Queue::default());
    let destroyer = Arc::clone(&queue);
    let db = cx
        .pool_with(|options| options.async_destroyer(destroyer))
        .await;
    (cx, db, queue)
}

/// `assert_difference -> { M.count }, n do perform_enqueued_jobs end`: the change in the count.
macro_rules! performed {
    ($queue:expr, $db:expr, $model:ty) => {{
        let before = <$model>::query().count().on(&$db).await.unwrap();
        $queue.perform(&$db).await;
        <$model>::query().count().on(&$db).await.unwrap() - before
    }};
}

#[tokio::test]
async fn activejob__destroy_association_async__test_has_one() {
    let (_cx, db, queue) = open().await;
    let content = AjContent::new()
        .set(AjContent::title, "hello")
        .create()
        .on(&db)
        .await
        .unwrap();
    let book = AjBook::new()
        .set(AjBook::name, "Arr, matey!")
        .create()
        .on(&db)
        .await
        .unwrap();
    book.assoc(AjBook::content)
        .set(&content)
        .on(&db)
        .await
        .unwrap();
    book.destroy().on(&db).await.unwrap();
    check("L234", &performed!(queue, db, AjContent));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_enqueues_has_one_to_be_deleted_with_custom_primary_key(
) {
    let (_cx, db, queue) = open().await;
    let child = AjHasOne::new().create().on(&db).await.unwrap();
    let parent = AjParent::new().create().on(&db).await.unwrap();
    parent
        .assoc(AjParent::dl_keyed_has_one)
        .set(&child)
        .on(&db)
        .await
        .unwrap();
    parent.destroy().on(&db).await.unwrap();
    check("L250", &performed!(queue, db, AjHasOne));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_has_many() {
    let (_cx, db, queue) = open().await;
    let mut essays = Vec::new();
    for name in ["Der be treasure", "Der be rum"] {
        essays.push(
            AjEssay::new()
                .set(AjEssay::name, name)
                .create()
                .on(&db)
                .await
                .unwrap(),
        );
    }
    let book = AjBook::new()
        .set(AjBook::name, "Arr, matey!")
        .create()
        .on(&db)
        .await
        .unwrap();
    for essay in &essays {
        book.assoc(AjBook::essays)
            .push(essay)
            .on(&db)
            .await
            .unwrap();
    }
    book.destroy().on(&db).await.unwrap();
    check("L267", &performed!(queue, db, AjEssay));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_has_many_with_sti_parent_class_destroys_all_children_class_records(
) {
    let (_cx, db, queue) = open().await;
    let book = AjBook::new().create().on(&db).await.unwrap();
    let book_id = i64::from(*book.id.get());
    AjLongEssay::new()
        .set(AjLongEssay::book_id, book_id)
        .create()
        .on(&db)
        .await
        .unwrap();
    AjShortEssay::new()
        .set(AjShortEssay::book_id, book_id)
        .create()
        .on(&db)
        .await
        .unwrap();
    book.destroy().on(&db).await.unwrap();
    check("L281", &performed!(queue, db, AjEssay));
}

/// `DestroyAsyncParent.create!` with one `DlKeyedHasMany`, whose own key is the foreign key.
async fn parent_with_a_keyed_child(db: &Db) -> AjParent {
    let parent = AjParent::new().create().on(db).await.unwrap();
    parent
        .assoc(AjParent::dl_keyed_has_many)
        .create(AjHasMany::new())
        .on(db)
        .await
        .unwrap();
    parent
}

#[tokio::test]
async fn activejob__destroy_association_async__test_enqueues_the_has_many_to_be_deleted_with_custom_primary_key(
) {
    let (_cx, db, queue) = open().await;
    let parent = parent_with_a_keyed_child(&db).await;
    parent.destroy().on(&db).await.unwrap();
    check("L294", &performed!(queue, db, AjHasMany));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_has_many_associated_with_composite_primary_key()
{
    let (_cx, db, queue) = open().await;
    let book = AjCpkBook::new()
        .set(AjCpkBook::author_id, 1)
        .set(AjCpkBook::id, 1)
        .create()
        .on(&db)
        .await
        .unwrap();
    for (id, title) in [(1, "Chapter 1"), (2, "Chapter 2")] {
        book.assoc(AjCpkBook::chapters)
            .create(
                AjChapter::new()
                    .set(AjChapter::id, id)
                    .set(AjChapter::title, title),
            )
            .on(&db)
            .await
            .unwrap();
    }

    let destroyed = book.destroy().on(&db).await;
    check_held("L307#0", &["assert_nothing_raised"], destroyed.is_ok());
    check("L307#1", &queue.len());

    let (difference, sql) = capture(async { performed!(queue, db, AjChapter) }).await;
    check("L312", &difference);
    let deletes: Vec<_> = sql
        .statements
        .iter()
        .filter(|s| s.starts_with("DELETE"))
        .collect();
    check("L318", &deletes.len());
    for (i, delete) in deletes.iter().enumerate() {
        check_match(
            &format!("L321#{i}"),
            delete,
            r#""cpk_chapters"\."author_id" ="#,
        );
    }
}

#[tokio::test]
async fn activejob__destroy_association_async__test_not_enqueue_the_job_if_transaction_is_not_committed(
) {
    let (_cx, db, queue) = open().await;
    let parent = parent_with_a_keyed_child(&db).await;
    let mut destroyed = false;
    let out: loco_orm::Result<()> = db
        .transaction(async |tx| {
            destroyed = parent.destroy().on(tx).await.is_ok();
            Err(loco_orm::Error::Configuration("rollback".into()))
        })
        .await;
    check_held(
        "L334#0",
        &["assert_nothing_raised"],
        destroyed && out.is_err(),
    );
    check("L334#1", &queue.len());
}

#[tokio::test]
async fn activejob__destroy_association_async__test_don_t_enqueue_with_no_relations() {
    let (_cx, db, queue) = open().await;
    let parent = AjParent::new().create().on(&db).await.unwrap();
    parent.destroy().on(&db).await.unwrap();
    check("L421", &queue.len());
}

/// A row that needs what loco-orm does not have yet: counted as failing on both databases.
macro_rules! gaps {
    ($($name:ident => $slug:literal),+ $(,)?) => {$(
        #[tokio::test]
        async fn $name() {
            // The gap stops the row on every database.
            let _ = gap($slug);
        }
    )+};
}

gaps! {
    activejob__destroy_association_async__test_destroying_a_record_destroys_the_has_many_through_records_using_a_job => "destroy-async-through",
    activejob__destroy_association_async__test_destroying_a_record_destroys_has_many_through_associated_by_composite_primary_key_using_a_job => "destroy-async-through",
    activejob__destroy_association_async__test_destroying_a_scoped_has_many_through_only_deletes_within_the_scope_deleted => "destroy-async-through",
    activejob__destroy_association_async__test_enqueues_the_has_many_through_to_be_deleted_with_custom_primary_key => "destroy-async-through",
    activejob__destroy_association_async__test_enqueues_multiple_jobs_if_count_of_dependent_records_to_destroy_is_greater_than_batch_size => "destroy-async-batch-size",
    activejob__destroy_association_async__test_belongs_to => "destroy-async-belongs-to",
    activejob__destroy_association_async__test_belongs_to_associated_by_composite_primary_key => "destroy-async-belongs-to",
    activejob__destroy_association_async__test_enqueues_belongs_to_to_be_deleted_with_custom_primary_key => "destroy-async-belongs-to",
    activejob__destroy_association_async__test_polymorphic_belongs_to => "destroy-async-belongs-to",
    activejob__destroy_association_async__test_has_many_ensures_function_for_parent => "destroy-async-owner-check",
    activejob__destroy_association_async__test_has_one_ensures_function_for_parent => "destroy-async-owner-check",
    activejob__destroy_association_async__test_enqueues_belongs_to_to_be_deleted_with_ensuring_function => "destroy-async-belongs-to",
    activejob__destroy_association_async__test_rollback_prevents_jobs_from_being_enqueued => "destroy-async-through",
}
