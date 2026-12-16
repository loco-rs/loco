//! Fixtures (D1878): authors, posts (belonging to an author), tags (habtm through `posts_tags`) and
//! polymorphic comments. The fixture files in `fixtures/` are read by both sides.

use loco_orm::fixtures::Fixtures;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateFixtures;

impl Change for CreateFixtures {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(30);
            t.boolean("active");
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(60);
            t.integer("views");
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.foreign_key("author_id", "authors", "id");
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_join_table("posts", "tags", |t| {
            t.index(["tag_id", "post_id"]);
        });
        s.create_table("comments", |t| {
            t.id();
            t.string("body").limit(30);
            t.morph("commentable");
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_fixtures", CreateFixtures),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(author: Author)]
#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub views: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_and_belongs_to_many(posts: Post, join_table = "posts_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
    #[polymorphic(Post, Author)]
    pub commentable: Commentable,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

const AUTHORS: &str = include_str!("../fixtures/authors.yml");
const POSTS: &str = include_str!("../fixtures/posts.yml");
const TAGS: &str = include_str!("../fixtures/tags.yml");
const COMMENTS: &str = include_str!("../fixtures/comments.yml");

/// The `<%= .. %>` tags the fixture files use: integer arithmetic and `identify`.
fn erb(expr: &str) -> loco_orm::Result<String> {
    let expr = expr.trim();
    if let Some(label) = expr
        .strip_prefix("ActiveRecord::FixtureSet.identify(:")
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return Ok(loco_orm::fixtures::identify(label).to_string());
    }
    for op in ['+', '*'] {
        if let Some((a, b)) = expr.split_once(op) {
            let (a, b): (i64, i64) = (
                a.trim().parse().map_err(bad)?,
                b.trim().parse().map_err(bad)?,
            );
            return Ok(if op == '+' { a + b } else { a * b }.to_string());
        }
    }
    Err(bad(expr))
}

fn bad(e: impl std::fmt::Display) -> loco_orm::Error {
    loco_orm::Error::Configuration(format!("unsupported ERB tag: {e}"))
}

/// The corpus fixtures, written at the corpus instant. Posts come before authors: the load does not
/// check foreign keys, as Rails' `disable_referential_integrity` does not.
pub fn fixtures(now: Timestamp) -> loco_orm::Result<Fixtures> {
    Ok(Fixtures::new()
        .at(now)
        .chunk_rows(1000)
        .with_template(erb)
        .table::<Post>(POSTS)?
        .table::<Author>(AUTHORS)?
        .table::<Tag>(TAGS)?
        .table::<Comment>(COMMENTS)?
        .refer(Post::author)
        .habtm(Post::tags)
        .refer_morph("commentable", Comment::commentable))
}
