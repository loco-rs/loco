//! loco-orm models for the b1-b5 harness: `users` and `posts`, same columns as every other stack.
use loco_orm::prelude::*;

#[model(table_name = "users")]
#[has_many(posts: Post)]
#[has_many(images: Image, as = imageable)]
pub struct User {
    pub id: Id<User>,
    pub email: String,
    pub name: String,
    pub created_at: Timestamp,
}

#[model(table_name = "posts")]
#[belongs_to(user: User)]
#[has_many(comments: Comment)]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(images: Image, as = imageable)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i64,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Hooked variant for b3/b4 "with hooks": before_create/before_update only (P9 may skip BEGIN/COMMIT).
#[model(table_name = "posts", callbacks)]
pub struct HookedPost {
    pub id: Id<HookedPost>,
    pub user_id: Id<User>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i64,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
impl Callbacks for HookedPost {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        std::hint::black_box(new.get(HookedPost::title));
        Ok(())
    }
    fn before_update(_c: &mut Draft<'_, Self>) -> Result<()> {
        Ok(())
    }
}

/// Same hooks plus a no-op `after_write`: keeps the transaction (control, no P9 skip).
#[model(table_name = "posts", callbacks)]
pub struct TxPost {
    pub id: Id<TxPost>,
    pub user_id: Id<User>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i64,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
impl Callbacks for TxPost {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        std::hint::black_box(new.get(TxPost::title));
        Ok(())
    }
    fn before_update(_c: &mut Draft<'_, Self>) -> Result<()> {
        Ok(())
    }
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        Ok(())
    }
}

pub const SQLITE_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS posts",
    "DROP TABLE IF EXISTS users",
    "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL, created_at DATETIME NOT NULL)",
    "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT NULL, \
     votes INTEGER NOT NULL DEFAULT 0, published_at DATETIME NULL, created_at DATETIME NOT NULL, updated_at DATETIME NOT NULL)",
];
pub const SQLITE_INDEX: &str = "CREATE INDEX posts_user_id ON posts(user_id)";

pub const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS posts",
    "DROP TABLE IF EXISTS users",
    "CREATE TABLE users (id BIGSERIAL PRIMARY KEY, email TEXT NOT NULL UNIQUE, name TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL)",
    "CREATE TABLE posts (id BIGSERIAL PRIMARY KEY, user_id BIGINT NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT NULL, \
     votes BIGINT NOT NULL DEFAULT 0, published_at TIMESTAMPTZ NULL, created_at TIMESTAMPTZ NOT NULL, updated_at TIMESTAMPTZ NOT NULL)",
];
pub const POSTGRES_INDEX: &str = "CREATE INDEX posts_user_id ON posts(user_id)";

impl Post {
    /// Rails `scope :popular, -> { where("votes >= 5") }`.
    pub fn popular(q: Query<Self>) -> Query<Self> {
        q.filter(Post::votes.ge(5))
    }
}

#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
    pub created_at: Timestamp,
}

#[model(table_name = "tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

#[model(table_name = "taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "images")]
pub struct Image {
    pub id: Id<Image>,
    pub url: String,
    #[morph_to(User, Post)]
    pub imageable: Imageable,
}

// ---- broader ops (c1-c11): extra tables, identical DDL and seed on every stack ----
pub const EXTRA_DROP: [&str; 4] = [
    "DROP TABLE IF EXISTS images",
    "DROP TABLE IF EXISTS taggings",
    "DROP TABLE IF EXISTS tags",
    "DROP TABLE IF EXISTS comments",
];
pub const EXTRA_SQLITE_DDL: [&str; 8] = [
    "CREATE TABLE comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), body TEXT NOT NULL, created_at DATETIME NOT NULL)",
    "CREATE INDEX comments_post_id ON comments(post_id)",
    "CREATE TABLE tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), tag_id INTEGER NOT NULL REFERENCES tags(id))",
    "CREATE INDEX taggings_post_id ON taggings(post_id)",
    "CREATE INDEX taggings_tag_id ON taggings(tag_id)",
    "CREATE TABLE images (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, imageable_type TEXT NOT NULL, imageable_id INTEGER NOT NULL)",
    "CREATE INDEX images_imageable ON images(imageable_type, imageable_id)",
];
pub const EXTRA_POSTGRES_DDL: [&str; 8] = [
    "CREATE TABLE comments (id BIGSERIAL PRIMARY KEY, post_id BIGINT NOT NULL REFERENCES posts(id), body TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL)",
    "CREATE INDEX comments_post_id ON comments(post_id)",
    "CREATE TABLE tags (id BIGSERIAL PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE taggings (id BIGSERIAL PRIMARY KEY, post_id BIGINT NOT NULL REFERENCES posts(id), tag_id BIGINT NOT NULL REFERENCES tags(id))",
    "CREATE INDEX taggings_post_id ON taggings(post_id)",
    "CREATE INDEX taggings_tag_id ON taggings(tag_id)",
    "CREATE TABLE images (id BIGSERIAL PRIMARY KEY, url TEXT NOT NULL, imageable_type TEXT NOT NULL, imageable_id BIGINT NOT NULL)",
    "CREATE INDEX images_imageable ON images(imageable_type, imageable_id)",
];
/// Seed for the extra tables, run once after the 100 users x 10 posts: 3 comments and 2 tags for each
/// of the first 1000 posts, 20 tags, 50 images on users 1..50 and 50 on posts 1..50.
pub const EXTRA_SEED: [&str; 5] = [
    "INSERT INTO comments (post_id, body, created_at) SELECT p.id, 'comment', '2024-01-01 00:00:00' FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2 UNION ALL SELECT 3) k WHERE p.id <= 1000",
    "INSERT INTO tags (name) VALUES ('t1'),('t2'),('t3'),('t4'),('t5'),('t6'),('t7'),('t8'),('t9'),('t10'),('t11'),('t12'),('t13'),('t14'),('t15'),('t16'),('t17'),('t18'),('t19'),('t20')",
    "INSERT INTO taggings (post_id, tag_id) SELECT p.id, ((p.id * 2 + k.n) % 20) + 1 FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2) k WHERE p.id <= 1000",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'u.png', 'User', id FROM users WHERE id <= 50",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'p.png', 'Post', id FROM posts WHERE id <= 50",
];
