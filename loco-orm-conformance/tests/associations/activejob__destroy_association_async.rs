//! `activerecord/test/activejob/destroy_association_async_test.rb`: `dependent: :destroy_async`.
//!
//! `perform_enqueued_jobs` is a queue the test drains by hand: the pool's `AsyncDestroyer` keeps the
//! jobs, and [`Queue::perform`] runs them.
#![allow(non_snake_case)]

use std::sync::{Arc, Mutex, PoisonError};

use loco_orm::{AsyncDestroyer, DestroyJob};
use loco_orm_conformance::ar::aj::*;
use loco_orm_conformance::prelude::*;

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

    /// `assert_raises DestroyAssociationAsyncError { perform_enqueued_jobs }`: whether the first job failed
    /// because its owner is still there.
    async fn refused(&self, db: &Db) -> bool {
        let jobs = std::mem::take(&mut *self.0.lock().unwrap());
        for job in jobs {
            if let Err(error) = job.run(db).await {
                return matches!(error, loco_orm::Error::OwnerNotDestroyed { .. });
            }
        }
        false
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
    // `essays.book_id` is a bigint there and `books.id` an integer: a typed `belongs_to` has one type.
    if db.dialect() == Dialect::Postgres {
        raw::execute("ALTER TABLE essays ALTER COLUMN book_id TYPE integer")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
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

/// `Tag.create!(name: "Der be treasure")` and `Tag.create!(name: "Der be rum")`.
async fn two_tags(db: &Db) -> [AjTag; 2] {
    let tag = async |name: &str| {
        AjTag::new()
            .set(AjTag::name, name)
            .create()
            .on(db)
            .await
            .unwrap()
    };
    [tag("Der be treasure").await, tag("Der be rum").await]
}

/// `owner.tags << [tag, tag2]`.
macro_rules! tagged {
    ($db:expr, $owner:ident) => {{
        let tags = two_tags(&$db).await;
        let owner = $owner::new().create().on(&$db).await.unwrap();
        for tag in &tags {
            owner.assoc($owner::tags).push(tag).on(&$db).await.unwrap();
        }
        (owner, tags)
    }};
}

/// The `DELETE`s of a run of the jobs, in order.
fn deletes(sql: &[String]) -> Vec<&String> {
    sql.iter().filter(|s| s.starts_with("DELETE")).collect()
}

#[tokio::test]
async fn activejob__destroy_association_async__test_destroying_a_record_destroys_the_has_many_through_records_using_a_job(
) {
    let (_cx, db, queue) = open().await;
    let (book, _) = tagged!(db, AjBook);
    let destroyed = book.destroy().on(&db).await;
    check_held("L41#0", &["assert_nothing_raised"], destroyed.is_ok());
    check("L41#1", &queue.len());
    check("L45", &performed!(queue, db, AjTag));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_destroying_a_record_destroys_has_many_through_associated_by_composite_primary_key_using_a_job(
) {
    let (_cx, db, queue) = open().await;
    let post = AjBlogPost::new()
        .set(AjBlogPost::blog_id, 1)
        .create()
        .on(&db)
        .await
        .unwrap();
    for name in ["Short Read", "Science"] {
        let tag = AjShardedTag::new()
            .set(AjShardedTag::blog_id, 1)
            .set(AjShardedTag::name, name)
            .create()
            .on(&db)
            .await
            .unwrap();
        post.assoc(AjBlogPost::tags)
            .push(&tag)
            .on(&db)
            .await
            .unwrap();
    }
    let destroyed = post.destroy().on(&db).await;
    check_held("L64#0", &["assert_nothing_raised"], destroyed.is_ok());
    check("L64#1", &queue.len());

    let (difference, sql) = capture(async { performed!(queue, db, AjShardedTag) }).await;
    check("L69", &difference);
    let deletes = deletes(&sql.statements);
    check("L75", &deletes.len());
    for (i, delete) in deletes.iter().enumerate() {
        check_match(
            &format!("L78#{i}"),
            delete,
            r#""sharded_tags"\."blog_id" ="#,
        );
    }
}

#[tokio::test]
async fn activejob__destroy_association_async__test_destroying_a_scoped_has_many_through_only_deletes_within_the_scope_deleted(
) {
    let (_cx, db, queue) = open().await;
    let (parent, [tag, tag2]) = tagged!(db, AjScopedBook);
    let parent = parent.reload().on(&db).await.unwrap();
    parent.destroy().on(&db).await.unwrap();
    check("L97", &performed!(queue, db, AjTag));
    check_err("L100", &tag2.reload().on(&db).await);
    check("L103", &tag.reload().on(&db).await.unwrap());
}

#[tokio::test]
async fn activejob__destroy_association_async__test_enqueues_the_has_many_through_to_be_deleted_with_custom_primary_key(
) {
    let (_cx, db, queue) = open().await;
    let first = AjHasManyThrough::new().create().on(&db).await.unwrap();
    let second = AjHasManyThrough::new().create().on(&db).await.unwrap();
    let parent = AjParent::new().create().on(&db).await.unwrap();
    for child in [&second, &first] {
        parent
            .assoc(AjParent::dl_keyed_has_many_through)
            .push(child)
            .on(&db)
            .await
            .unwrap();
    }
    parent.destroy().on(&db).await.unwrap();
    let joins = AjJoin::query().count().on(&db).await.unwrap();
    let children = performed!(queue, db, AjHasManyThrough);
    // The assertion around it, on the join rows, is not recorded apart.
    let joins = AjJoin::query().count().on(&db).await.unwrap() - joins;
    check("L118", &(joins == -2).then_some(children));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_enqueues_multiple_jobs_if_count_of_dependent_records_to_destroy_is_greater_than_batch_size(
) {
    let (_cx, db, queue) = open().await;
    let (book, tags) = tagged!(db, AjBatchBook);
    let destroyed = book.destroy().on(&db).await;
    let ids: Vec<Vec<String>> = queue
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|job| job.ids().to_vec())
        .collect();
    let expected: Vec<Vec<String>> = tags
        .iter()
        .map(|tag| vec![format!("{:?}", tag.id)])
        .collect();
    check_held("L141#0", &["assert_nothing_raised"], destroyed.is_ok());
    // `assert_enqueued_with`: the job it found, whose arguments the block accepts.
    check_held("L141#1", &["assert"], ids == expected);
    check("L147", &performed!(queue, db, AjTag));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_belongs_to() {
    let (_cx, db, queue) = open().await;
    let book = AjBook::new()
        .set(AjBook::name, "Arr, matey!")
        .create()
        .on(&db)
        .await
        .unwrap();
    let essay = AjEssay::new()
        .set(AjEssay::name, "Der be treasure")
        .set(AjEssay::book_id, book.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    essay.destroy().on(&db).await.unwrap();
    check("L163", &performed!(queue, db, AjBook));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_belongs_to_associated_by_composite_primary_key()
{
    let (_cx, db, queue) = open().await;
    let post = AjBlogPost::new()
        .set(AjBlogPost::blog_id, 1)
        .create()
        .on(&db)
        .await
        .unwrap();
    let comment = AjComment::new()
        .set(AjComment::blog_id, 1)
        .set(AjComment::body, "Great post! :clap:")
        .set(AjComment::blog_post_id, post.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    let destroyed = comment.destroy().on(&db).await;
    check_held("L179#0", &["assert_nothing_raised"], destroyed.is_ok());
    check("L179#1", &queue.len());

    let (difference, sql) = capture(async { performed!(queue, db, AjBlogPost) }).await;
    check("L184", &difference);
    let deletes = deletes(&sql.statements);
    check("L190", &deletes.len());
    check_match("L191", deletes[0], r#""sharded_blog_posts"\."blog_id" ="#);
}

#[tokio::test]
async fn activejob__destroy_association_async__test_enqueues_belongs_to_to_be_deleted_with_custom_primary_key(
) {
    let (_cx, db, queue) = open().await;
    let parent = AjParent::new().create().on(&db).await.unwrap();
    let belongs = AjBelongsTo::new()
        .set(AjBelongsTo::destroy_async_parent_id, parent.parent_id)
        .create()
        .on(&db)
        .await
        .unwrap();
    belongs.destroy().on(&db).await.unwrap();
    check("L205", &performed!(queue, db, AjParent));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_polymorphic_belongs_to() {
    let (_cx, db, queue) = open().await;
    let writer = AjAuthor::new()
        .set(AjAuthor::name, "David")
        .create()
        .on(&db)
        .await
        .unwrap();
    let essay = AjEssay::new()
        .set(AjEssay::name, "Der be treasure")
        .set(AjEssay::writer, AjWriter::AjAuthor(writer.id))
        .create()
        .on(&db)
        .await
        .unwrap();
    essay.destroy().on(&db).await.unwrap();
    check("L219", &performed!(queue, db, AjAuthor));
}

/// `run_callbacks(:destroy)`, then `run_callbacks(:commit)`: the dependents of a record that stays.
async fn destroy_callbacks<M: loco_orm::Model>(record: &M, db: &Db) {
    db.transaction(async |tx| {
        record.__dependents(tx, false).await?;
        record.__dependents_after(tx).await
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn activejob__destroy_association_async__test_has_many_ensures_function_for_parent() {
    let (_cx, db, queue) = open().await;
    let (parent, _) = tagged!(db, AjSoftParent);
    destroy_callbacks(&parent, &db).await;
    let before = AjTag::query().count().on(&db).await.unwrap();
    let refused = queue.refused(&db).await;
    let after = AjTag::query().count().on(&db).await.unwrap();
    check_held(
        "L355",
        &["assert_no_difference"],
        refused && after == before,
    );

    // `DestroyAsyncParentSoftDelete#destroy`: `update(deleted: true)`, then the callbacks.
    let parent = parent
        .change()
        .set(AjSoftParent::deleted, true)
        .update()
        .on(&db)
        .await
        .unwrap();
    destroy_callbacks(&parent, &db).await;
    check("L362", &performed!(queue, db, AjTag));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_has_one_ensures_function_for_parent() {
    let (_cx, db, queue) = open().await;
    let parent = AjSoftParent::new().create().on(&db).await.unwrap();
    AjSoftHasOne::new()
        .set(AjSoftHasOne::destroy_async_parent_soft_delete_id, parent.id)
        .create()
        .on(&db)
        .await
        .unwrap();
    destroy_callbacks(&parent, &db).await;
    let before = AjSoftHasOne::query().count().on(&db).await.unwrap();
    let refused = queue.refused(&db).await;
    let after = AjSoftHasOne::query().count().on(&db).await.unwrap();
    check_held(
        "L379",
        &["assert_no_difference"],
        refused && after == before,
    );

    let parent = parent
        .change()
        .set(AjSoftParent::deleted, true)
        .update()
        .on(&db)
        .await
        .unwrap();
    destroy_callbacks(&parent, &db).await;
    check("L386", &performed!(queue, db, AjSoftHasOne));
}

#[tokio::test]
async fn activejob__destroy_association_async__test_enqueues_belongs_to_to_be_deleted_with_ensuring_function(
) {
    let (_cx, db, queue) = open().await;
    // `DestroyAsyncParentSoftDelete#destroy` is replaced by an update of `deleted`. The column that a
    // `destroy` writes instead of deleting the row is a time in loco-orm (`#[soft_delete]`).
    raw::execute("ALTER TABLE destroy_async_parent_soft_deletes ADD COLUMN deleted_at timestamp")
        .run()
        .on(&db)
        .await
        .unwrap();
    let parent = AjMarkedParent::new().create().on(&db).await.unwrap();
    let belongs = AjMarkedBelongsTo::new()
        .set(
            AjMarkedBelongsTo::destroy_async_parent_soft_delete_id,
            parent.id,
        )
        .create()
        .on(&db)
        .await
        .unwrap();
    destroy_callbacks(&belongs, &db).await;
    check_held("L403", &["assert_raises"], queue.refused(&db).await);
    let parent = parent.reload().on(&db).await.unwrap();
    check("L407", &parent.deleted_at);

    let belongs = belongs
        .change()
        .set(AjMarkedBelongsTo::deleted, true)
        .update()
        .on(&db)
        .await
        .unwrap();
    destroy_callbacks(&belongs, &db).await;
    queue.perform(&db).await;
    // The row is still there, marked.
    let parent = AjMarkedParent::query()
        .with_deleted()
        .filter(AjMarkedParent::id.eq(parent.id))
        .first()
        .on(&db)
        .await
        .unwrap()
        .expect("the marked row");
    check("L411", &parent.deleted_at.is_some());
}

#[tokio::test]
async fn activejob__destroy_association_async__test_rollback_prevents_jobs_from_being_enqueued() {
    let (_cx, db, queue) = open().await;
    let (book, _) = tagged!(db, AjBook);
    let out: loco_orm::Result<()> = db
        .transaction(async |tx| {
            book.destroy().on(tx).await?;
            Err(loco_orm::Error::Configuration("rollback".into()))
        })
        .await;
    check("L436", &out.is_err().then(|| queue.len()));
}
