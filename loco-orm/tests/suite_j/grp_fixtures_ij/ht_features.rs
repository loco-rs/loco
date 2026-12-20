//! Unit HT (D202): a `has_many … through` that keeps a count, writes a polymorphic source and
//! reads past the target's default scope; `distinct.sum`. Runs on SQLite always and on Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §105 is `guide_ht_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

/// `has_many :taggings, as: :taggable, counter_cache: :tags_count`; `has_many :tags, through:
/// :taggings`; the same with `dependent: :destroy` and its own count.
#[model(table_name = "ht_posts")]
#[has_many(taggings: Tagging, as = taggable, counter_cache = tags_count)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(tags_with_destroy: Tag, through = taggings, source = tag, dependent = delete,
    counter_cache = tags_with_destroy_count)]
#[has_many(tags_with_nullify: Tag, through = taggings, source = tag, dependent = nullify,
    counter_cache = tags_with_nullify_count)]
#[has_many(distinct_taggings: Tagging, as = taggable, scope = loco_orm::Query::distinct)]
#[has_many(tags_via_distinct: Tag, through = distinct_taggings, source = tag)]
#[has_many(distinct_tags: Tag, through = taggings, source = tag, scope = loco_orm::Query::distinct)]
#[has_many(newest_taggings: Tagging, as = taggable, scope = |q| q.order(Tagging::id.desc()))]
#[has_many(tags_by_name: Tag, through = newest_taggings, source = tag, scope = |q| q.reorder(Tag::name.asc()))]
#[has_many(tags_unordered: Tag, through = newest_taggings, source = tag, scope = |q| q.unscope(loco_orm::Clause::Order))]
#[has_many(readers: Reader, foreign_key = post_id)]
#[has_many(all_readers: Reader, foreign_key = post_id, scope = |q| q.unscope(Reader::skimmer))]
pub struct Post {
    pub id: Id<Post>,
    #[column(default)]
    pub tags_count: i32,
    #[column(default)]
    pub tags_with_destroy_count: i32,
    #[column(default)]
    pub tags_with_nullify_count: i32,
}

/// `has_many :tagged_posts, through: :taggings, source: :taggable, source_type: "Post"`.
#[model(table_name = "ht_tags")]
#[has_many(taggings: Tagging, foreign_key = tag_id)]
#[has_many(tagged_posts: Post, through = taggings, source = taggable, source_type = Post)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

/// `belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`.
#[model(table_name = "ht_taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    #[polymorphic(Post, counter_cache = tags_count)]
    pub taggable: TaggingTaggable,
}

/// `default_scope { where(skimmer: true) }`.
#[model(table_name = "ht_readers", default_scope = skimmers)]
pub struct Reader {
    pub id: Id<Reader>,
    pub post_id: Id<Post>,
    pub skimmer: bool,
}

fn skimmers(q: Query<Reader>) -> Query<Reader> {
    q.filter(Reader::skimmer.eq(true))
}

#[model(table_name = "ht_nums")]
pub struct Num {
    pub id: Id<Num>,
    pub n: i32,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE ht_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, tags_count INTEGER NOT NULL DEFAULT 0, tags_with_destroy_count INTEGER NOT NULL DEFAULT 0, tags_with_nullify_count INTEGER NOT NULL DEFAULT 0)",
    "CREATE TABLE ht_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE ht_taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, tag_id INTEGER, taggable_id INTEGER NOT NULL, taggable_type TEXT NOT NULL)",
    "CREATE TABLE ht_readers (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, skimmer BOOLEAN NOT NULL)",
    "CREATE TABLE ht_nums (id INTEGER PRIMARY KEY AUTOINCREMENT, n INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS ht_nums",
    "DROP TABLE IF EXISTS ht_readers",
    "DROP TABLE IF EXISTS ht_taggings",
    "DROP TABLE IF EXISTS ht_tags",
    "DROP TABLE IF EXISTS ht_posts",
    "CREATE TABLE ht_posts (id bigserial PRIMARY KEY, tags_count integer NOT NULL DEFAULT 0, tags_with_destroy_count integer NOT NULL DEFAULT 0, tags_with_nullify_count integer NOT NULL DEFAULT 0)",
    "CREATE TABLE ht_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE ht_taggings (id bigserial PRIMARY KEY, tag_id bigint, taggable_id bigint NOT NULL, taggable_type text NOT NULL)",
    "CREATE TABLE ht_readers (id bigserial PRIMARY KEY, post_id bigint NOT NULL, skimmer boolean NOT NULL)",
    "CREATE TABLE ht_nums (id bigserial PRIMARY KEY, n integer NOT NULL)",
];

async fn counts(post: &Post, db: &Transaction<'_>) -> Result<(i32, i32, i32)> {
    let post = Post::find(post.id).on(db).await?;
    Ok((
        post.tags_count,
        post.tags_with_destroy_count,
        post.tags_with_nullify_count,
    ))
}

fn snapshot(name: &str, build: impl Fn(Dialect) -> Result<String>, sqlite: &str, postgres: &str) {
    let (s, p) = (
        build(Dialect::Sqlite).unwrap(),
        build(Dialect::Postgres).unwrap(),
    );
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn the_orders_of_a_through_chain() {
    let post = Post {
        id: Id::new(1),
        tags_count: 0,
        tags_with_destroy_count: 0,
        tags_with_nullify_count: 0,
    };
    // `reorder` in the last hop replaces the target's own order only: the earlier link's order stays.
    snapshot(
        "reorder in the last hop",
        |d| post.related(Post::tags_by_name).to_sql(d),
        r#"SELECT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = ? AND "ht_taggings"."taggable_type" = ? ORDER BY "ht_tags"."name" ASC, "ht_taggings"."id" DESC"#,
        r#"SELECT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = $1 AND "ht_taggings"."taggable_type" = $2 ORDER BY "ht_tags"."name" ASC, "ht_taggings"."id" DESC"#,
    );
    // `distinct` comes from the head of the chain (the relation's own scope), not from a link
    // before it (Rails `add_constraints`).
    snapshot(
        "distinct on a link before the head",
        |d| post.related(Post::tags_via_distinct).to_sql(d),
        r#"SELECT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = ? AND "ht_taggings"."taggable_type" = ?"#,
        r#"SELECT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = $1 AND "ht_taggings"."taggable_type" = $2"#,
    );
    snapshot(
        "distinct on the head",
        |d| post.related(Post::distinct_tags).to_sql(d),
        r#"SELECT DISTINCT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = ? AND "ht_taggings"."taggable_type" = ?"#,
        r#"SELECT DISTINCT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = $1 AND "ht_taggings"."taggable_type" = $2"#,
    );
    // `unscope(:order)` in the last hop drops the earlier links' order.
    snapshot(
        "unscope order in the last hop",
        |d| post.related(Post::tags_unordered).to_sql(d),
        r#"SELECT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = ? AND "ht_taggings"."taggable_type" = ?"#,
        r#"SELECT "ht_tags"."id", "ht_tags"."name" FROM "ht_tags" INNER JOIN "ht_taggings" ON "ht_tags"."id" = "ht_taggings"."tag_id" WHERE "ht_taggings"."taggable_id" = $1 AND "ht_taggings"."taggable_type" = $2"#,
    );
}

#[test]
fn a_scope_that_unscopes_reads_past_the_default_scope() {
    let post = Post {
        id: Id::new(1),
        tags_count: 0,
        tags_with_destroy_count: 0,
        tags_with_nullify_count: 0,
    };
    snapshot(
        "unscope in a relation scope",
        |d| post.related(Post::all_readers).to_sql(d),
        r#"SELECT "ht_readers"."id", "ht_readers"."post_id", "ht_readers"."skimmer" FROM "ht_readers" WHERE "ht_readers"."post_id" = ?"#,
        r#"SELECT "ht_readers"."id", "ht_readers"."post_id", "ht_readers"."skimmer" FROM "ht_readers" WHERE "ht_readers"."post_id" = $1"#,
    );
    snapshot(
        "the default scope stays without it",
        |d| post.related(Post::readers).to_sql(d),
        r#"SELECT "ht_readers"."id", "ht_readers"."post_id", "ht_readers"."skimmer" FROM "ht_readers" WHERE "ht_readers"."skimmer" = ? AND "ht_readers"."post_id" = ?"#,
        r#"SELECT "ht_readers"."id", "ht_readers"."post_id", "ht_readers"."skimmer" FROM "ht_readers" WHERE "ht_readers"."skimmer" = $1 AND "ht_readers"."post_id" = $2"#,
    );
}

async fn guide_ht_page(db: &Db) -> Result<()> {
    db.transaction(async |tx| {
        let post = Post::new().create().on(tx).await?;

        // A plain unlink takes the join rows off the join model's counter (Rails `delete_all`
        // then `update_counter(-count, through_reflection)`).
        let tag = post
            .assoc(Post::tags)
            .create(Tag::new().set(Tag::name, "a"))
            .on(tx)
            .await?;
        assert_eq!(counts(&post, tx).await?, (1, 0, 0));
        post.assoc(Post::tags).delete(&tag).on(tx).await?;
        assert_eq!(counts(&post, tx).await?, (0, 0, 0));

        // `dependent: :destroy` destroys the join row and takes the relation's own count with it.
        let tag = post
            .assoc(Post::tags)
            .create(Tag::new().set(Tag::name, "b"))
            .on(tx)
            .await?;
        post.clone()
            .change()
            .set(Post::tags_with_destroy_count, 1)
            .update()
            .on(tx)
            .await?;
        assert_eq!(counts(&post, tx).await?, (1, 1, 0));
        post.assoc(Post::tags_with_destroy)
            .delete(&tag)
            .on(tx)
            .await?;
        assert_eq!(counts(&post, tx).await?, (0, 0, 0));

        // `dependent: :nullify` clears the tag on the join row: it stays, `tags_count` stays,
        // and the relation's own count goes.
        let np = Post::new().create().on(tx).await?;
        let tag = np
            .assoc(Post::tags)
            .create(Tag::new().set(Tag::name, "n"))
            .on(tx)
            .await?;
        np.clone()
            .change()
            .set(Post::tags_with_nullify_count, 1)
            .update()
            .on(tx)
            .await?;
        np.assoc(Post::tags_with_nullify)
            .delete(&tag)
            .on(tx)
            .await?;
        assert_eq!(counts(&np, tx).await?, (1, 0, 0));
        assert_eq!(
            Tagging::query()
                .filter(Tagging::tag_id.is_null())
                .count()
                .on(tx)
                .await?,
            1
        );
        assert_eq!(
            Tagging::query()
                .filter(Tagging::tag_id.eq(tag.id))
                .count()
                .on(tx)
                .await?,
            0
        );

        // A polymorphic source is written with its type: `tag.tagged_posts.create`.
        let tag = Tag::new().set(Tag::name, "c").create().on(tx).await?;
        let other = tag
            .assoc(Tag::tagged_posts)
            .create(Post::new())
            .on(tx)
            .await?;
        assert_eq!(other.related(Post::tags).count().on(tx).await?, 1);
        assert_eq!(counts(&other, tx).await?, (1, 0, 0));
        tag.assoc(Tag::tagged_posts).push(&post).on(tx).await?;
        assert_eq!(tag.related(Tag::tagged_posts).count().on(tx).await?, 2);
        // Replacing the targets removes the join rows and takes each target's counter down.
        tag.assoc(Tag::tagged_posts).replace(&[]).on(tx).await?;
        assert_eq!(tag.related(Tag::tagged_posts).count().on(tx).await?, 0);
        assert_eq!(counts(&other, tx).await?, (0, 0, 0));
        assert_eq!(counts(&post, tx).await?, (0, 0, 0));

        // `-> { unscope(where: :skimmer) }` reads past `default_scope { where(skimmer: true) }`.
        Reader::new()
            .set(Reader::post_id, post.id)
            .set(Reader::skimmer, true)
            .create()
            .on(tx)
            .await?;
        Reader::new()
            .set(Reader::post_id, post.id)
            .set(Reader::skimmer, false)
            .create()
            .on(tx)
            .await?;
        assert_eq!(post.related(Post::readers).count().on(tx).await?, 1);
        assert_eq!(post.related(Post::all_readers).count().on(tx).await?, 2);

        // `distinct.sum(:n)` is `SUM(DISTINCT n)`.
        for n in [1, 1, 2] {
            Num::new().set(Num::n, n).create().on(tx).await?;
        }
        assert_eq!(Num::query().sum(Num::n).on(tx).await?, Some(4));
        assert_eq!(Num::query().distinct().sum(Num::n).on(tx).await?, Some(3));
        assert_eq!(Num::query().average(Num::n).on(tx).await?, Some(4.0 / 3.0));
        assert_eq!(
            Num::query().distinct().average(Num::n).on(tx).await?,
            Some(1.5)
        );
        Ok::<_, Error>(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_ht_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ht_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_ht_page(&db).await
}
