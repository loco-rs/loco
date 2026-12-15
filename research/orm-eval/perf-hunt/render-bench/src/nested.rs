//! c1-style 3-level nested include (users -> posts -> comments) on SQLite, `NEST_ITERS` loads
//! (callgrind: `NEST_ITERS=0` is the setup run).
use loco_orm::prelude::*;

#[model(table = "users")]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(table = "posts")]
#[belongs_to(user: User)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
}

#[model(table = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let iters: usize = std::env::var("NEST_ITERS").ok().and_then(|s| s.parse().ok()).unwrap_or(20);
    let db = Db::connect("sqlite::memory:").await.expect("connect");
    {
        let raw = db.raw_connection();
        for ddl in [
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL, body TEXT NOT NULL)",
        ] {
            raw.execute(ddl).await.expect("ddl");
        }
        let mut sql = String::new();
        for u in 1..=5 {
            sql.push_str(&format!("INSERT INTO users (name) VALUES ('u{u}');"));
            for p in 1..=10 {
                sql.push_str(&format!("INSERT INTO posts (user_id, title) VALUES ({u}, 'p{u}-{p}');"));
            }
        }
        for post in 1..=50 {
            for c in 1..=5 {
                sql.push_str(&format!("INSERT INTO comments (post_id, body) VALUES ({post}, 'c{post}-{c}');"));
            }
        }
        for stmt in sql.split_inclusive(';') {
            raw.execute(stmt).await.expect("seed");
        }
    }
    for _ in 0..iters {
        let users = User::query()
            .with(User::posts.with(Post::comments))
            .all(&db)
            .await
            .expect("load");
        assert_eq!(users.len(), 5);
    }
}
