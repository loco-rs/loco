//! `owner.related(Rel).create(..)` links what it creates or refuses, `delete_ids` takes keys, a
//! `reload` reads the database, and the record writes that Rails begins with a read of every row.
//!
//! `SQLite` always, PostgreSQL when `ORM_PG_URL` is set.

use loco_orm::prelude::*;
use loco_orm::write::{Member, Owner};
use loco_orm::{raw, Cached, Error, Graph, Stamps};

use crate::common;

#[model(table_name = "rc_posts")]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_one(note: Comment, foreign_key = post_id)]
#[has_many(taggings: Tagging, foreign_key = post_id)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(vips: Tag, through = taggings, source = tag, scope = |q| q.filter(Tag::vip.eq(true)))]
#[has_many(watched: Tag, through = taggings, source = tag, before_add = no_stop, before_remove = no_keep)]
#[has_many(tag_notes: Comment, through = tags, source = notes)]
#[has_and_belongs_to_many(topics: Topic, join_table = "rc_posts_topics")]
#[has_many(pictures: Picture, as = imageable, primary_key = slug)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub slug: String,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
    pub read_at: Option<Timestamp>,
}

#[model(table_name = "rc_comments")]
#[belongs_to(post: Post, foreign_key = post_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
    pub tag_id: Option<Id<Tag>>,
}

#[model(table_name = "rc_taggings")]
#[belongs_to(post: Post, foreign_key = post_id)]
#[belongs_to(tag: Tag, foreign_key = tag_id)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "rc_tags")]
#[has_many(notes: Comment, foreign_key = tag_id)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
    #[column(default)]
    pub vip: bool,
}

#[model(table_name = "rc_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub name: String,
}

/// The reference holds the post's `slug`, not its id.
#[model(table_name = "rc_pictures")]
pub struct Picture {
    pub id: Id<Picture>,
    #[polymorphic(Post, primary_key = slug)]
    pub imageable: PictureImageable,
}

fn no_stop(_: Owner<'_, Post>, tag: Member<'_, Tag>) -> loco_orm::Result<()> {
    let name = match tag {
        Member::New(values) => values.get(Tag::name),
        Member::Stored(row) => Some(row.name.clone()),
    };
    if name.as_deref() == Some("stop") {
        return Err(Error::Configuration("stopped".into()));
    }
    Ok(())
}

fn no_keep(_: Owner<'_, Post>, tag: Member<'_, Tag>) -> loco_orm::Result<()> {
    if tag.stored().is_some_and(|row| row.name == "keep") {
        return Err(Error::Configuration("kept".into()));
    }
    Ok(())
}

async fn dbs(name: &str) -> Vec<Db> {
    let mut out = vec![Db::connect("sqlite::memory:").await.unwrap()];
    out.extend(common::pg(name).await);
    for db in &out {
        let (id, time) = match db.dialect() {
            loco_orm::Dialect::Postgres => ("id BIGSERIAL PRIMARY KEY", "TIMESTAMPTZ"),
            _ => ("id INTEGER PRIMARY KEY AUTOINCREMENT", "TIMESTAMP"),
        };
        for (table, columns) in [
            (
                "rc_posts",
                format!("title TEXT NOT NULL, slug TEXT NOT NULL, updated_at {time} NOT NULL, read_at {time}"),
            ),
            ("rc_comments", "post_id BIGINT, tag_id BIGINT".to_owned()),
            ("rc_taggings", "post_id BIGINT NOT NULL, tag_id BIGINT NOT NULL".to_owned()),
            ("rc_tags", "name TEXT NOT NULL, vip BOOLEAN NOT NULL DEFAULT FALSE".to_owned()),
            ("rc_topics", "name TEXT NOT NULL".to_owned()),
            (
                "rc_pictures",
                "imageable_type TEXT NOT NULL, imageable_id TEXT NOT NULL".to_owned(),
            ),
        ] {
            raw::execute(&format!("CREATE TABLE {table} ({id}, {columns})"))
                .run()
                .on(db)
                .await
                .unwrap();
        }
        raw::execute(
            "CREATE TABLE rc_posts_topics (post_id BIGINT NOT NULL, topic_id BIGINT NOT NULL)",
        )
        .run()
        .on(db)
        .await
        .unwrap();
    }
    out
}

async fn post(db: &Db, title: &str) -> Post {
    Post::new()
        .set(Post::title, title)
        .set(Post::slug, format!("{title}-slug"))
        .create()
        .on(db)
        .await
        .unwrap()
}

fn tag(name: &str) -> impl loco_orm::write::NewRow<Tag> + loco_orm::write::PartialRow<Tag> {
    Tag::new().set(Tag::name, name)
}

/// `post.tags.create(..)`, `post.tags.where(..).first_or_create` and the like write the join row.
#[tokio::test]
async fn a_row_created_through_a_many_to_many_is_linked() {
    for db in &dbs("rc_link").await {
        let post = post(db, "a").await;
        let one = post
            .related(Post::tags)
            .create(tag("one"))
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            post.related(Post::tags).ids().on(db).await.unwrap(),
            [one.id]
        );
        let named = |name: &str| {
            post.related(Post::tags)
                .filter(Tag::name.eq(name.to_owned()))
        };
        let (two, made) = named("two")
            .first_or_create(Tag::new())
            .on(db)
            .await
            .unwrap();
        assert!(made);
        let (again, made) = named("two")
            .first_or_create(Tag::new())
            .on(db)
            .await
            .unwrap();
        assert_eq!((again.id, made), (two.id, false));
        let (_, made) = post
            .related(Post::tags)
            .find_or_create_by(Tag::name.eq("three"), Tag::new())
            .on(db)
            .await
            .unwrap();
        assert!(made);
        post.related(Post::tags)
            .create_all([tag("four"), tag("five")])
            .on(db)
            .await
            .unwrap();
        assert_eq!(post.related(Post::tags).count().on(db).await.unwrap(), 5);
        // the relation's scope fills the row, as before
        let vip = post
            .related(Post::vips)
            .create(tag("six"))
            .on(db)
            .await
            .unwrap();
        assert!(vip.vip);
        assert_eq!(post.related(Post::vips).count().on(db).await.unwrap(), 1);
        // the proxy's query is the same query
        post.assoc(Post::tags)
            .query()
            .create(tag("seven"))
            .on(db)
            .await
            .unwrap();
        assert_eq!(post.related(Post::tags).count().on(db).await.unwrap(), 7);

        let topic = Topic::new().set(Topic::name, "x");
        let topic = post
            .related(Post::topics)
            .create(topic)
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            post.related(Post::topics).ids().on(db).await.unwrap(),
            [topic.id]
        );

        // a callback that stops it leaves neither row
        let tags = Tag::query().count().on(db).await.unwrap();
        assert!(post
            .related(Post::watched)
            .create(tag("stop"))
            .on(db)
            .await
            .is_err());
        assert_eq!(Tag::query().count().on(db).await.unwrap(), tags);
    }
}

/// What cannot be linked is refused: a nested `through`, a bulk write.
#[tokio::test]
async fn a_row_that_cannot_be_linked_is_refused() {
    for db in &dbs("rc_refuse").await {
        let post = post(db, "a").await;
        let nested = post
            .related(Post::tag_notes)
            .create(Comment::new())
            .on(db)
            .await;
        assert!(
            matches!(nested, Err(Error::Unsupported { .. })),
            "{nested:?}"
        );
        assert!(post
            .related(Post::tags)
            .insert_all([tag("x")])
            .run()
            .on(db)
            .await
            .is_err());
        let upsert = post
            .related(Post::tags)
            .upsert_all([tag("x")])
            .on_conflict(Tag::id);
        assert!(upsert.ignore().run().on(db).await.is_err());
        assert_eq!(Tag::query().count().on(db).await.unwrap(), 0);
        assert_eq!(Comment::query().count().on(db).await.unwrap(), 0);
        // a `has_many` takes both
        post.related(Post::comments)
            .insert_all([Comment::new()])
            .run()
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            post.related(Post::comments).count().on(db).await.unwrap(),
            1
        );
    }
}

/// `Post.new.comments.create`: "You cannot call create unless the parent is saved".
#[tokio::test]
async fn an_unsaved_owner_creates_nothing() {
    for db in &dbs("rc_unsaved").await {
        let refused = |made: loco_orm::Result<Comment>| {
            assert!(
                matches!(
                    made,
                    Err(Error::OwnerNotSaved {
                        model: "Post",
                        association: "comments"
                    })
                ),
                "{made:?}"
            );
        };
        refused(
            Post::new()
                .related(Post::comments)
                .create(Comment::new())
                .on(db)
                .await,
        );
        // a key it was given does not make it a stored row
        let keyed = || {
            Post::new()
                .set(Post::id, Id::new(7))
                .related(Post::comments)
        };
        refused(keyed().create(Comment::new()).on(db).await);
        refused(
            keyed()
                .first_or_create(Comment::new())
                .on(db)
                .await
                .map(|(row, _)| row),
        );
        assert!(Post::new()
            .related(Post::tags)
            .create(tag("x"))
            .on(db)
            .await
            .is_err());
        let bulk = keyed().insert_all([Comment::new()]).run().on(db).await;
        assert!(matches!(bulk, Err(Error::OwnerNotSaved { .. })), "{bulk:?}");
        assert_eq!(Comment::query().count().on(db).await.unwrap(), 0);
        assert_eq!(Tag::query().count().on(db).await.unwrap(), 0);
        // reading is what it was
        assert_eq!(keyed().count().on(db).await.unwrap(), 0);
        // how a row is created is no part of what a query is
        let post = post(db, "a").await;
        let same = Post::new().set(Post::id, post.id).related(Post::comments);
        assert!(same == post.related(Post::comments).unloaded());
    }
}

/// `post.tags.delete(1, 2)`: the join rows go by key; nothing is read.
#[tokio::test]
async fn delete_ids_unlinks_by_key() {
    for db in &dbs("rc_delete").await {
        let post = post(db, "a").await;
        let mut ids = Vec::new();
        for name in ["one", "two", "keep"] {
            ids.push(
                post.related(Post::tags)
                    .create(tag(name))
                    .on(db)
                    .await
                    .unwrap()
                    .id,
            );
        }
        let other = self::post(db, "b").await;
        let tags = other.assoc(Post::tags);
        tags.set_ids(ids.clone()).on(db).await.unwrap();

        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        db.on_statement(move |event| log.lock().unwrap().push(event.sql().to_owned()));
        let missing = Id::new(999);
        assert_eq!(
            post.assoc(Post::tags)
                .delete_ids([ids[0], missing])
                .on(db)
                .await
                .unwrap(),
            1
        );
        let sql = std::mem::take(&mut *seen.lock().unwrap());
        assert!(!sql.iter().any(|s| s.starts_with("SELECT")), "{sql:?}");
        assert_eq!(
            post.related(Post::tags)
                .order(Tag::id)
                .ids()
                .on(db)
                .await
                .unwrap(),
            ids[1..]
        );
        assert_eq!(tags.query().count().on(db).await.unwrap(), 3);
        assert_eq!(Tag::query().count().on(db).await.unwrap(), 3);

        // remove callbacks are run, and stop it as a whole
        let watched = other.assoc(Post::watched);
        assert!(watched.delete_ids([ids[1], ids[2]]).on(db).await.is_err());
        assert_eq!(other.related(Post::tags).count().on(db).await.unwrap(), 3);
        assert_eq!(watched.delete_ids([ids[1]]).on(db).await.unwrap(), 1);

        let topics = post.assoc(Post::topics);
        let topic = topics
            .create(Topic::new().set(Topic::name, "x"))
            .on(db)
            .await
            .unwrap();
        assert_eq!(topics.delete_ids([topic.id]).on(db).await.unwrap(), 1);
        assert_eq!(topics.query().count().on(db).await.unwrap(), 0);
        let comments = post.assoc(Post::comments);
        let comment = comments.create(Comment::new()).on(db).await.unwrap();
        assert_eq!(
            comments
                .delete_ids([comment.id, Id::new(99)])
                .on(db)
                .await
                .unwrap(),
            1
        );
        assert_eq!(comment.reload().on(db).await.unwrap().post_id, None);
    }
}

/// `reload` empties the query cache first, so what it answers is in the table.
#[tokio::test]
async fn a_reload_reads_past_the_query_cache() {
    for db in &dbs("rc_reload").await {
        let post = post(db, "a").await;
        let comment = post
            .assoc(Post::comments)
            .create(Comment::new())
            .on(db)
            .await
            .unwrap();
        let tag = post
            .assoc(Post::tags)
            .create(tag("one"))
            .on(db)
            .await
            .unwrap();
        let cache = Cached::new(db);
        // each is read, changed past the cache, and reloaded
        let mut comments = post.assoc(Post::comments).load().on(&cache).await.unwrap();
        let mut tags = post.assoc(Post::tags).load().on(&cache).await.unwrap();
        post.reload().on(&cache).await.unwrap();
        post.assoc(Post::note).reload().on(&cache).await.unwrap();
        comment
            .assoc(Comment::post)
            .reload()
            .on(&cache)
            .await
            .unwrap();
        for sql in [
            "UPDATE rc_posts SET title = 'b'",
            "DELETE FROM rc_comments",
            "DELETE FROM rc_taggings",
        ] {
            raw::execute(sql).run().on(db).await.unwrap();
        }
        let _ = tag;
        assert!(comments.reload().on(&cache).await.unwrap().is_empty());
        assert!(tags.reload().on(&cache).await.unwrap().is_empty());
        assert_eq!(post.reload().on(&cache).await.unwrap().title, "b");
        assert!(post
            .assoc(Post::note)
            .reload()
            .on(&cache)
            .await
            .unwrap()
            .is_none());
        let parent = comment
            .assoc(Comment::post)
            .reload()
            .on(&cache)
            .await
            .unwrap();
        assert_eq!(parent.unwrap().title, "b");
    }
}

/// `Post.update([1, 2, 3], ..)` finds every row before it updates one.
#[tokio::test]
async fn update_ids_writes_nothing_when_a_row_is_missing() {
    for db in &dbs("rc_ids").await {
        let (a, b) = (post(db, "a").await, post(db, "b").await);
        let rename = |i: usize, change: PostChangeset<loco_orm::OneRow>| {
            change.set(Post::title, format!("n{i}"))
        };
        let missing = Post::query()
            .update_ids([a.id, Id::new(99), b.id], rename)
            .on(db)
            .await;
        assert!(
            matches!(missing, Err(Error::NotFound { .. })),
            "{missing:?}"
        );
        assert_eq!(a.reload().on(db).await.unwrap().title, "a");
        let done = Post::query()
            .update_ids([b.id, a.id], rename)
            .on(db)
            .await
            .unwrap();
        assert_eq!(
            done.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(),
            ["n0", "n1"]
        );
    }
}

/// `update_columns(title: "x", touch: ..)`.
#[tokio::test]
async fn update_columns_touches() {
    for db in &dbs("rc_touch").await {
        let then = "2020-01-01T00:00:00Z".parse::<Timestamp>().unwrap();
        let day = "2024-03-31T12:00:00Z".parse::<Timestamp>().unwrap();
        let post = post(db, "a").await;
        let old = async || {
            post.change()
                .set(Post::updated_at, then)
                .update_columns()
                .on(db)
                .await
                .unwrap()
        };
        let title = |post: Post, title: &str| post.change().set(Post::title, title);

        let row = title(old().await, "b")
            .update_columns_touching(Stamps::now())
            .on(db)
            .await
            .unwrap();
        assert!(row.updated_at > then && row.title == "b" && row.read_at.is_none());
        let named = Stamps::at(day).and(Post::read_at);
        let row = title(old().await, "c")
            .update_columns_touching(named)
            .on(db)
            .await
            .unwrap();
        assert_eq!((row.updated_at, row.read_at), (day, Some(day)));
        assert_eq!(row.reload().on(db).await.unwrap().read_at, Some(day));
        // a column that is set keeps its value, and stamps alone are a write
        let set = row.change().set(Post::updated_at, then);
        let row = set
            .update_columns_touching(Stamps::at(day))
            .on(db)
            .await
            .unwrap();
        assert_eq!(row.updated_at, then);
        let row = row
            .change()
            .update_columns_touching(Stamps::at(day))
            .on(db)
            .await
            .unwrap();
        assert_eq!(row.updated_at, day);
    }
}

/// A polymorphic field with `primary_key = slug` is linked by the slug, by the graph as elsewhere.
#[tokio::test]
async fn a_graph_links_a_polymorphic_parent_by_its_primary_key() {
    for db in &dbs("rc_morph").await {
        let stored = post(db, "a").await;
        let new = Post::new().set(Post::title, "b").set(Post::slug, "b-slug");
        Graph::create(Picture::new())
            .belongs_to_morph(Picture::imageable, Graph::of(&stored))
            .save()
            .on(db)
            .await
            .unwrap();
        Graph::create(Picture::new())
            .belongs_to_morph(Picture::imageable, new)
            .save()
            .on(db)
            .await
            .unwrap();
        for post in Post::query().all().on(db).await.unwrap() {
            assert_eq!(
                post.related(Post::pictures).count().on(db).await.unwrap(),
                1,
                "{}",
                post.slug
            );
        }
    }
}

/// `firm.clients.include?(client)` on a record held through a `through` or a many-to-many.
#[tokio::test]
async fn a_graph_includes_what_every_attachment_holds() {
    let db = &dbs("rc_holds").await[0];
    let post = post(db, "a").await;
    let one = Tag::query().create(tag("one")).on(db).await.unwrap();
    let topic = Topic::new()
        .set(Topic::name, "x")
        .create()
        .on(db)
        .await
        .unwrap();
    let comment = Comment::new().create().on(db).await.unwrap();
    let graph = Graph::of(&post)
        .through(Post::tags, Graph::of(&one))
        .habtm(Post::topics, Graph::of(&topic));
    assert!(graph.includes(Post::tags, &one));
    assert!(!graph.includes(Post::vips, &one));
    assert!(graph.includes(Post::topics, &topic));
    assert!(!graph.includes(Post::comments, &comment));
    let child = Graph::of(&comment).belongs_to(Comment::post, Graph::of(&post));
    assert!(child.includes(Comment::post, &post));
}

/// A write through one cache empties those of the blocks around it, over another pool of the same
/// database too; a cache outside them is left alone.
#[tokio::test]
async fn a_write_empties_the_caches_of_the_enclosing_blocks() {
    let file = tempfile_path("rc_two");
    let url = format!("sqlite://{file}?mode=rwc");
    let a = Db::connect(&url).await.unwrap();
    let b = Db::connect(&url).await.unwrap();
    raw::execute("CREATE TABLE rc_topics (id INTEGER PRIMARY KEY, name TEXT NOT NULL)")
        .run()
        .on(&a)
        .await
        .unwrap();
    let topic = || Topic::new().set(Topic::name, "x").create();
    let outside = Cached::new(&a);
    Topic::query().count().on(&outside).await.unwrap();
    a.cached(async |a| {
        assert_eq!(Topic::query().count().on(a).await.unwrap(), 0);
        b.cached(async |b| topic().on(b).await.unwrap()).await;
        assert_eq!(Topic::query().count().on(a).await.unwrap(), 1);
        // a cache named for the statement
        topic().on(&Cached::new(&b)).await.unwrap();
        assert_eq!(Topic::query().count().on(a).await.unwrap(), 2);
        // a `reload` is a write as far as the cache goes, and so on both sides
        let row = Topic::query().first().on(a).await.unwrap().unwrap();
        b.cached(async |b| row.reload().on(b).await.unwrap()).await;
        assert!(a.is_empty());
    })
    .await;
    assert_eq!(outside.len(), 1);
    drop((a, b));
    std::fs::remove_file(file).ok();
}

fn tempfile_path(name: &str) -> String {
    let file = std::env::temp_dir().join(format!("{name}_{}.sqlite", std::process::id()));
    file.to_str().unwrap().to_owned()
}
