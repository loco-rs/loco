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
            ("cq_taggings", "post_id BIGINT NOT NULL, tag_id BIGINT NOT NULL"),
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
        assert_eq!(sent!((db, log), null.assoc(Post::comments).is_empty()), (true, 0));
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
                assert_eq!(sent!((db, log), post.assoc($rel).collection().size()), (0, 1));
                assert_eq!(sent!((db, log), post.assoc($rel).collection().empty()), (true, 1));
            };
        }
        check!(Post::plain);
        check!(Post::idle);
        check!(Post::taggings);

        // `empty?` asks for one row, not for a count
        let plain = post.assoc(Post::plain).collection();
        assert_eq!(sent!((db, log), plain.empty()), (true, 1));
        let sql = log.lock().unwrap().join(";");
        assert!(sql.contains("LIMIT 1"), "{sql}");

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
