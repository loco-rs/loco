//! `size`, `empty?`, `any?` and `none?` of a collection whose owner has an active `counter_cache`
//! come from the owner's column, without a statement (Rails `has_active_cached_counter?`).
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

use crate::common;

#[model(table_name = "cq_posts")]
#[has_many(comments: Comment, foreign_key = post_id, counter_cache = comments_count)]
#[has_many(plain: Comment, foreign_key = post_id)]
#[has_many(idle: Comment, foreign_key = post_id, counter_cache(column = comments_count, active = false))]
#[has_many(first_two: Comment, foreign_key = post_id, counter_cache = comments_count, scope = |q| q.limit(2))]
#[has_many(taggings: Tagging, foreign_key = post_id)]
#[has_many(tags: Tag, through = taggings, source = tag, counter_cache = tags_count)]
pub struct Post {
    pub id: Id<Post>,
    pub comments_count: Option<i32>,
    #[column(default)]
    pub tags_count: i64,
}

#[model(table_name = "cq_comments")]
#[belongs_to(post: Post, foreign_key = post_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
}

#[model(table_name = "cq_taggings")]
#[belongs_to(post: Post, foreign_key = post_id)]
#[belongs_to(tag: Tag, foreign_key = tag_id)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "cq_tags")]
pub struct Tag {
    pub id: Id<Tag>,
}

type Log = Arc<Mutex<Vec<String>>>;

async fn dbs(name: &str) -> Vec<(Db, Log)> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        for (table, columns) in [
            (
                "cq_posts",
                "comments_count INTEGER, tags_count BIGINT NOT NULL DEFAULT 0",
            ),
            ("cq_comments", "post_id BIGINT"),
            (
                "cq_taggings",
                "post_id BIGINT NOT NULL, tag_id BIGINT NOT NULL",
            ),
            ("cq_tags", ""),
        ] {
            let id = match db.dialect() {
                loco_orm::Dialect::Postgres => "id BIGSERIAL PRIMARY KEY",
                _ => "id INTEGER PRIMARY KEY AUTOINCREMENT",
            };
            let comma = if columns.is_empty() { "" } else { ", " };
            raw::execute(&format!("CREATE TABLE {table} ({id}{comma}{columns})"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
    }
    out.into_iter()
        .map(|db| {
            let log = Log::default();
            let seen = log.clone();
            db.on_statement(move |event| seen.lock().unwrap().push(event.sql().to_owned()));
            (db, log)
        })
        .collect()
}

/// A post whose counter says `count`, whatever its rows are.
async fn post(db: &Db, count: Option<i32>, tags: i64) -> Post {
    let post = Post::new()
        .set(Post::comments_count, count)
        .set(Post::tags_count, tags)
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(post.comments_count, count);
    post
}

/// The answer of a read and how many statements it sent.
macro_rules! sent {
    (($db:ident, $log:ident), $read:expr) => {{
        $log.lock().unwrap().clear();
        let answer = $read.on($db).await.unwrap();
        let statements = $log.lock().unwrap().len();
        (answer, statements)
    }};
}

#[tokio::test]
async fn the_proxy_reads_the_counter() {
    for (db, log) in &dbs("cq_proxy").await {
        // the column disagrees with the rows (there are none), so its use shows
        let some = post(db, Some(3), 2).await;
        let comments = some.assoc(Post::comments);
        assert_eq!(sent!((db, log), comments.size()), (3, 0));
        assert_eq!(sent!((db, log), comments.is_empty()), (false, 0));
        assert_eq!(sent!((db, log), comments.any()), (true, 0));
        assert_eq!(sent!((db, log), comments.has_none()), (false, 0));

        // a `through` that names its own counter
        let tags = some.assoc(Post::tags);
        assert_eq!(sent!((db, log), tags.size()), (2, 0));
        assert_eq!(sent!((db, log), tags.is_empty()), (false, 0));

        // Rails `[limit_value, count].min`
        assert_eq!(sent!((db, log), some.assoc(Post::first_two).size()), (2, 0));

        // NULL is `nil.to_i`
        let null = post(db, None, 0).await;
        assert_eq!(sent!((db, log), null.assoc(Post::comments).size()), (0, 0));
        assert_eq!(
            sent!((db, log), null.assoc(Post::comments).is_empty()),
            (true, 0)
        );
        assert_eq!(sent!((db, log), null.assoc(Post::tags).any()), (false, 0));
    }
}

#[tokio::test]
async fn without_an_active_counter_the_rows_are_asked() {
    for (db, log) in &dbs("cq_rows").await {
        let post = post(db, Some(3), 0).await;
        macro_rules! check {
            ($rel:expr) => {
                assert_eq!(sent!((db, log), post.assoc($rel).size()), (0, 1));
                assert_eq!(sent!((db, log), post.assoc($rel).is_empty()), (true, 1));
                assert_eq!(sent!((db, log), post.assoc($rel).any()), (false, 1));
                assert_eq!(sent!((db, log), post.assoc($rel).has_none()), (true, 1));
                assert_eq!(
                    sent!((db, log), post.assoc($rel).collection().size()),
                    (0, 1)
                );
                assert_eq!(
                    sent!((db, log), post.assoc($rel).collection().empty()),
                    (true, 1)
                );
            };
        }
        check!(Post::plain);
        check!(Post::idle);
        check!(Post::taggings);

        // `empty?` asks for one row, not for a count
        let plain = post.assoc(Post::plain).collection();
        assert_eq!(sent!((db, log), plain.empty()), (true, 1));
        let sql = log.lock().unwrap().join(";");
        // the limit is a bound value
        assert!(
            sql.starts_with("SELECT 1 AS one ") && sql.contains(" LIMIT "),
            "{sql}"
        );
        assert!(!sql.contains("COUNT"), "{sql}");

        // a new record in the target answers `empty?` without a statement
        let mut built = post.assoc(Post::plain).collection();
        built.build(Comment::new());
        assert_eq!(sent!((db, log), built.empty()), (false, 0));
        assert_eq!(sent!((db, log), built.any()), (true, 0));
    }
}

#[tokio::test]
async fn an_unloaded_collection_reads_the_counter_and_keeps_it_in_step() {
    for (db, log) in &dbs("cq_collection").await {
        let post = post(db, Some(0), 0).await;
        let proxy = post.assoc(Post::comments);
        let mut comments = proxy.collection();
        assert_eq!(sent!((db, log), comments.size()), (0, 0));
        assert_eq!(sent!((db, log), comments.empty()), (true, 0));
        assert_eq!(sent!((db, log), comments.has_none()), (true, 0));

        // `<<` and `delete` move the owner's count in memory
        let one = proxy.create(Comment::new()).on(db).await.unwrap();
        comments.append(one.clone());
        assert_eq!(sent!((db, log), comments.size()), (1, 0));
        assert_eq!(sent!((db, log), comments.any()), (true, 0));

        // new records in the target are counted on top, and join the count when saved
        comments.build(Comment::new());
        assert_eq!(sent!((db, log), comments.size()), (2, 0));
        assert_eq!(comments.save_built().on(db).await.unwrap(), 1);
        assert_eq!(sent!((db, log), comments.size()), (2, 0));

        comments.remove(&one);
        assert_eq!(sent!((db, log), comments.size()), (1, 0));

        // loaded rows win over the counter, which answers again after `reset`
        assert_eq!(comments.load().on(db).await.unwrap().len(), 2);
        assert_eq!(sent!((db, log), comments.size()), (2, 0));
        comments.remove(&one);
        comments.remove(&one);
        comments.reset();
        assert_eq!(sent!((db, log), comments.size()), (0, 0));
    }
}

/// Once something was written through a proxy the owner's column is old, so the rows are counted.
/// The column says 3 throughout and there are no rows, so each answer shows its source.
#[tokio::test]
async fn a_proxy_that_wrote_counts_the_rows() {
    for (db, log) in &dbs("cq_wrote").await {
        let post = post(db, Some(3), 2).await;
        let loose = Comment::new().create().on(db).await.unwrap();
        macro_rules! counts {
            ($comments:ident, $write:expr, $rows:expr) => {{
                let $comments = post.assoc(Post::comments);
                assert_eq!(sent!((db, log), $comments.size()), (3, 0));
                $write;
                assert_eq!(
                    sent!((db, log), $comments.size()),
                    ($rows, 1),
                    stringify!($write)
                );
                assert_eq!(
                    sent!((db, log), $comments.clone().is_empty()),
                    ($rows == 0, 1)
                );
                assert_eq!(
                    sent!((db, log), $comments.collection().size()),
                    ($rows as usize, 1)
                );
            }};
        }
        counts!(c, c.create(Comment::new()).on(db).await.unwrap(), 1);
        counts!(c, c.create_all([Comment::new()]).on(db).await.unwrap(), 2);
        counts!(c, c.build(Comment::new()).create().on(db).await.unwrap(), 3);
        counts!(c, c.push(&loose).on(db).await.unwrap(), 4);
        counts!(
            c,
            c.insert_all([Comment::new()]).run().on(db).await.unwrap(),
            5
        );
        counts!(c, c.delete(&loose).on(db).await.unwrap(), 4);
        counts!(
            c,
            c.replace(std::slice::from_ref(&loose))
                .on(db)
                .await
                .unwrap(),
            1
        );
        counts!(c, c.set_ids([loose.id]).on(db).await.unwrap(), 1);
        counts!(c, c.destroy(&loose).on(db).await.unwrap(), 0);
        counts!(
            c,
            c.first_or_create(Comment::new()).on(db).await.unwrap(),
            1
        );
        counts!(c, c.clear().on(db).await.unwrap(), 0);
        counts!(c, c.destroy_all().on(db).await.unwrap(), 0);

        let tags = post.assoc(Post::tags);
        assert_eq!(sent!((db, log), tags.size()), (2, 0));
        let tag = tags.create(Tag::new()).on(db).await.unwrap();
        assert_eq!(sent!((db, log), tags.size()), (1, 1));
        tags.delete(&tag).on(db).await.unwrap();
        assert_eq!(sent!((db, log), tags.is_empty()), (true, 1));

        // the relation's own limit, from the column and from the rows
        let two = post.assoc(Post::first_two);
        assert_eq!(sent!((db, log), two.size()), (2, 0));
        for _ in 0..3 {
            two.create(Comment::new()).on(db).await.unwrap();
        }
        assert_eq!(sent!((db, log), two.size()), (2, 1));
        assert_eq!(two.load().on(db).await.unwrap().len(), 2);
    }
}

/// A collection follows the writes it is told of, and counts the rows after any other.
#[tokio::test]
async fn a_collection_that_missed_a_write_counts_the_rows() {
    for (db, log) in &dbs("cq_missed").await {
        let post = post(db, Some(0), 0).await;
        let proxy = post.assoc(Post::comments);
        let mut comments = proxy.collection();
        let one = proxy.create(Comment::new()).on(db).await.unwrap();
        proxy.create(Comment::new()).on(db).await.unwrap();
        comments.append(one);
        assert_eq!(sent!((db, log), comments.size()), (2, 1));

        // a bulk write forgets the rows, and the count with them
        let mut comments = post
            .reload()
            .on(db)
            .await
            .unwrap()
            .assoc(Post::comments)
            .collection();
        comments.load().on(db).await.unwrap();
        let more = comments.insert_all([Comment::new(), Comment::new()]);
        comments.write(more, db).await.unwrap();
        assert!(!comments.loaded());
        assert_eq!(sent!((db, log), comments.size()), (4, 1));
        assert_eq!(sent!((db, log), comments.any()), (true, 1));
    }
}
