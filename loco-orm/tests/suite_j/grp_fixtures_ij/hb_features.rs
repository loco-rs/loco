//! Unit HB (D218): a Rails reflection is typed relation metadata (`RelationInfo::describe`,
//! `chain_of`, `habtm_join_table`), and an association extension is a trait implemented for the
//! writer proxy over one relation, reading the collection through `query()`. SQL snapshots for
//! SQLite and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL`
//! is set. `docs/guide/querying.md` §118 is `guide_reflection_page`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::load::chain_of;
use loco_orm::prelude::*;
use loco_orm::write::{HabtmOf, HasManyOf};
use loco_orm::{habtm_join_table, raw, Dialect, RelationInfo};

/// `has_many :posts`, `has_many :comments, through: :posts`, `has_one :essay, primary_key: :name`.
#[model(table_name = "hb_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_one(essay: Essay, foreign_key = writer_name, primary_key = name)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

/// `belongs_to :author`, `has_many :comments` (the foreign key is the model's own name),
/// `has_and_belongs_to_many :tags`.
#[model(table_name = "hb_posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
#[has_and_belongs_to_many(tags: Tag, join_table = "hb_posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
}

#[model(table_name = "hb_comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
    pub body: String,
}

#[model(table_name = "hb_tags")]
#[has_and_belongs_to_many(posts: Post, join_table = "hb_posts_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

/// `belongs_to :writer, primary_key: :name`.
#[model(table_name = "hb_essays")]
#[belongs_to(writer: Author, foreign_key = writer_name, primary_key = name)]
pub struct Essay {
    pub id: Id<Essay>,
    pub writer_name: Option<String>,
}

/// `has_many :comments do def find_most_recent .. end`, as a trait over the proxy of that one
/// relation.
trait CommentsExtension {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Comment>>;
}

impl CommentsExtension for HasManyOf<'_, post::comments> {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Comment>> {
        self.query().order(Comment::id.desc()).first().on(db).await
    }
}

/// `has_and_belongs_to_many :tags do def find_most_recent .. end`.
trait TagsExtension {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Tag>>;
}

impl TagsExtension for HabtmOf<'_, post::tags> {
    async fn find_most_recent<E: Executor>(&self, db: &E) -> Result<Option<Tag>> {
        self.query().order(Tag::id.desc()).first().on(db).await
    }
}

const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE hb_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE hb_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER, \
     title TEXT NOT NULL)",
    "CREATE TABLE hb_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER, \
     body TEXT NOT NULL)",
    "CREATE TABLE hb_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE hb_posts_tags (post_id INTEGER NOT NULL, tag_id INTEGER NOT NULL)",
    "CREATE TABLE hb_essays (id INTEGER PRIMARY KEY AUTOINCREMENT, writer_name TEXT)",
];

const POSTGRES_DDL: [&str; 12] = [
    "DROP TABLE IF EXISTS hb_essays",
    "DROP TABLE IF EXISTS hb_posts_tags",
    "DROP TABLE IF EXISTS hb_tags",
    "DROP TABLE IF EXISTS hb_comments",
    "DROP TABLE IF EXISTS hb_posts",
    "DROP TABLE IF EXISTS hb_authors",
    "CREATE TABLE hb_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE hb_posts (id bigserial PRIMARY KEY, author_id bigint, title text NOT NULL)",
    "CREATE TABLE hb_comments (id bigserial PRIMARY KEY, post_id bigint, body text NOT NULL)",
    "CREATE TABLE hb_tags (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE hb_posts_tags (post_id bigint NOT NULL, tag_id bigint NOT NULL)",
    "CREATE TABLE hb_essays (id bigserial PRIMARY KEY, writer_name text)",
];

#[test]
fn reflection_is_typed_relation_metadata() {
    let posts = RelationInfo::describe(Author::posts);
    assert_eq!(posts.kind, "has_many");
    assert_eq!(posts.name, "posts");
    assert_eq!(posts.model, "Author");
    assert_eq!(posts.target, "Post");
    assert_eq!(posts.target_table, "hb_posts");
    assert_eq!(
        posts.foreign_key.map(loco_orm::RelColumn::name),
        Some("author_id")
    );
    assert_eq!(
        posts.association_primary_key.map(loco_orm::RelColumn::name),
        Some("id")
    );
    assert_eq!(
        posts
            .active_record_primary_key
            .map(loco_orm::RelColumn::name),
        Some("id")
    );
    assert!(posts.collection && !posts.through && !posts.nested);
    assert_eq!(posts.chain, 1);

    // `has_one :essay, primary_key: :name`: the owner's column the link starts from.
    let essay = RelationInfo::describe(Author::essay);
    assert_eq!(
        essay
            .active_record_primary_key
            .map(loco_orm::RelColumn::name),
        Some("name")
    );
    assert_eq!(
        essay.foreign_key.map(loco_orm::RelColumn::name),
        Some("writer_name")
    );
    assert!(!essay.collection);

    // `belongs_to :writer, primary_key: :name`: the target column it finds the author by.
    let writer = RelationInfo::describe(Essay::writer);
    assert_eq!(
        writer.foreign_key.map(loco_orm::RelColumn::name),
        Some("writer_name")
    );
    assert_eq!(
        writer
            .association_primary_key
            .map(loco_orm::RelColumn::name),
        Some("name")
    );
    assert_eq!(
        writer
            .active_record_primary_key
            .map(loco_orm::RelColumn::name),
        None
    );

    // A `through` has one foreign key per link, and walks the links of both relations.
    let comments = RelationInfo::describe(Author::comments);
    assert!(comments.through && !comments.nested && comments.collection);
    assert_eq!(comments.foreign_key.map(loco_orm::RelColumn::name), None);
    assert_eq!(
        comments
            .association_primary_key
            .map(loco_orm::RelColumn::name),
        Some("id")
    );
    assert_eq!(comments.chain, 2);
    let names: Vec<_> = chain_of(Author::comments).iter().map(|r| r.name).collect();
    assert_eq!(names, ["comments", "posts"]);

    // The default foreign key of a `has_many` is the model's own name.
    assert_eq!(
        RelationInfo::describe(Post::comments)
            .foreign_key
            .map(loco_orm::RelColumn::name),
        Some("post_id")
    );

    let tags = RelationInfo::describe(Post::tags);
    assert_eq!(tags.kind, "has_and_belongs_to_many");
    assert_eq!(tags.join_table, Some("hb_posts_tags"));
    assert!(tags.collection);
    assert_eq!(RelationInfo::describe(Post::author).join_table, None);
}

#[test]
fn the_join_table_rails_derives() {
    assert_eq!(
        habtm_join_table("categories", "products"),
        "categories_products"
    );
    assert_eq!(
        habtm_join_table("products", "categories"),
        "categories_products"
    );
    assert_eq!(
        habtm_join_table("catalog_categories", "catalog_products"),
        "catalog_categories_products"
    );
    assert_eq!(
        habtm_join_table("catalog_products", "catalog_categories"),
        "catalog_categories_products"
    );
    assert_eq!(
        habtm_join_table("catalog_categories", "content_pages"),
        "catalog_categories_content_pages"
    );
    assert_eq!(habtm_join_table("posts", "tags"), "posts_tags");
}

#[track_caller]
fn snap(name: &str, build: impl Fn(Dialect) -> Result<String>, sqlite: &str, postgres: &str) {
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn an_extension_reads_the_collection_as_a_query() {
    let post = Post {
        id: Id::new(1),
        author_id: None,
        title: "Welcome".to_owned(),
    };
    snap(
        "habtm query",
        |d| {
            post.assoc(Post::tags)
                .query()
                .order(Tag::id.desc())
                .to_sql(d)
        },
        r#"SELECT "hb_tags"."id", "hb_tags"."name" FROM "hb_tags" INNER JOIN "hb_posts_tags" ON "hb_tags"."id" = "hb_posts_tags"."tag_id" WHERE "hb_posts_tags"."post_id" = ? ORDER BY "hb_tags"."id" DESC"#,
        r#"SELECT "hb_tags"."id", "hb_tags"."name" FROM "hb_tags" INNER JOIN "hb_posts_tags" ON "hb_tags"."id" = "hb_posts_tags"."tag_id" WHERE "hb_posts_tags"."post_id" = $1 ORDER BY "hb_tags"."id" DESC"#,
    );
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let david = Author::new()
        .set(Author::name, "David")
        .create()
        .on(db)
        .await?;
    let welcome = Post::new()
        .set(Post::author_id, david.id)
        .set(Post::title, "Welcome")
        .create()
        .on(db)
        .await?;
    for body in ["first", "second"] {
        welcome
            .assoc(Post::comments)
            .create(Comment::new().set(Comment::body, body))
            .on(db)
            .await?;
    }
    for name in ["rails", "rust"] {
        welcome
            .assoc(Post::tags)
            .create(Tag::new().set(Tag::name, name))
            .on(db)
            .await?;
    }
    Ok(())
}

/// `post.comments.find_most_recent`, `post.tags.find_most_recent` and the reflection of both.
async fn guide_reflection_page(db: &Db) -> Result<()> {
    let welcome = Post::query().order(Post::id).first().on(db).await?.unwrap();
    let newest = welcome
        .assoc(Post::comments)
        .find_most_recent(db)
        .await?
        .unwrap();
    assert_eq!(newest.body, "second");
    let newest_tag = welcome
        .assoc(Post::tags)
        .find_most_recent(db)
        .await?
        .unwrap();
    assert_eq!(newest_tag.name, "rust");
    assert_eq!(
        RelationInfo::describe(Post::tags).join_table,
        Some("hb_posts_tags")
    );
    Ok(())
}

#[tokio::test]
async fn sqlite_then_postgres() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    seed(&db, &SQLITE_DDL).await?;
    guide_reflection_page(&db).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("hb_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    seed(&db, &POSTGRES_DDL).await?;
    guide_reflection_page(&db).await?;
    for statement in &POSTGRES_DDL[..6] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
