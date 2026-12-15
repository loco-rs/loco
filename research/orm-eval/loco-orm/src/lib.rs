//! loco-orm models for the b1-b5 harness: `users` and `posts`, same columns as every other stack.
use loco_orm::prelude::*;

#[model(table = "users")]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub email: String,
    pub name: String,
    pub created_at: Timestamp,
}

#[model(table = "posts")]
#[belongs_to(user: User)]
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
#[model(table = "posts", callbacks)]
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
#[model(table = "posts", callbacks)]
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
