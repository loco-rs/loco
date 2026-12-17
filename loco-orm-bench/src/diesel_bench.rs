//! Diesel: `find`, `order().limit().load()`, `insert_into().get_result()`, `update().set()
//! .get_result()` and `belonging_to().grouped_by()`. Diesel is synchronous and holds one
//! connection; the benchmark drives it from the async harness without yielding.

use diesel::prelude::*;

use crate::common::{Backend, Target, POSTS_PER_USER, SEEDED_POSTS, USERS};
use crate::timed;

diesel::table! {
    bench_users (id) {
        id -> BigInt,
        name -> Text,
        email -> Text,
    }
}

diesel::table! {
    bench_posts (id) {
        id -> BigInt,
        user_id -> BigInt,
        title -> Text,
        body -> Nullable<Text>,
        votes -> Integer,
    }
}

diesel::joinable!(bench_posts -> bench_users (user_id));
diesel::allow_tables_to_appear_in_same_query!(bench_users, bench_posts);

#[derive(Queryable, Selectable, Identifiable, Clone, Debug)]
#[diesel(table_name = bench_users)]
#[allow(dead_code)]
struct User {
    id: i64,
    name: String,
    email: String,
}

#[derive(Queryable, Selectable, Identifiable, Associations, Clone, Debug)]
#[diesel(table_name = bench_posts, belongs_to(User))]
#[allow(dead_code)]
struct Post {
    id: i64,
    user_id: i64,
    title: String,
    body: Option<String>,
    votes: i32,
}

#[derive(Insertable)]
#[diesel(table_name = bench_posts)]
struct NewPost {
    user_id: i64,
    title: String,
}

macro_rules! contender {
    ($name:ident, $conn:ty, $connect:ident) => {
        pub struct $name {
            conn: $conn,
            n: u64,
        }

        impl $name {
            fn connect(t: &Target) -> Result<Self, String> {
                Ok($name {
                    conn: $connect(t)?,
                    n: 0,
                })
            }

            fn pass(&mut self, op: usize, iters: usize) -> Result<f64, String> {
                use bench_posts::dsl as p;
                use bench_users::dsl as u;
                let e = |e: diesel::result::Error| e.to_string();
                let conn = &mut self.conn;
                let sink = USERS as i64 + 1;
                Ok(match op {
                    0 => timed!(iters, |i| {
                        let id = (i % SEEDED_POSTS as usize) as i64 + 1;
                        let post: Post = p::bench_posts
                            .find(id)
                            .select(Post::as_select())
                            .first(conn)
                            .map_err(e)?;
                        assert_eq!(post.id, id);
                        std::hint::black_box(post)
                    }),
                    1 => timed!(iters, |_i| {
                        let posts: Vec<Post> = p::bench_posts
                            .order(p::id.asc())
                            .limit(100)
                            .select(Post::as_select())
                            .load(conn)
                            .map_err(e)?;
                        // reason: the seeded list is 100 rows; a pass that read fewer would time the wrong work.
                        assert_eq!(posts.len(), 100);
                        assert_eq!(posts[0].id, 1);
                        std::hint::black_box(posts)
                    }),
                    2 => timed!(iters, |i| {
                        let new = NewPost {
                            user_id: sink,
                            title: format!("new {i}"),
                        };
                        let post: Post = diesel::insert_into(bench_posts::table)
                            .values(&new)
                            .returning(Post::as_returning())
                            .get_result(conn)
                            .map_err(e)?;
                        assert!(post.id > SEEDED_POSTS);
                        std::hint::black_box(post)
                    }),
                    3 => timed!(iters, |_i| {
                        self.n += 1;
                        let title = format!("t{}", self.n);
                        let post: Post = diesel::update(p::bench_posts.find(1_i64))
                            .set(p::title.eq(&title))
                            .returning(Post::as_returning())
                            .get_result(conn)
                            .map_err(e)?;
                        assert_eq!(post.title, title);
                        std::hint::black_box(post)
                    }),
                    _ => timed!(iters, |_i| {
                        let users: Vec<User> = u::bench_users
                            .order(u::id.asc())
                            .limit(100)
                            .select(User::as_select())
                            .load(conn)
                            .map_err(e)?;
                        let posts: Vec<Post> = Post::belonging_to(&users)
                            .select(Post::as_select())
                            .load(conn)
                            .map_err(e)?;
                        let grouped = posts.grouped_by(&users);
                        assert_eq!(users.len(), USERS);
                        assert_eq!(
                            grouped.iter().map(Vec::len).sum::<usize>(),
                            USERS * POSTS_PER_USER
                        );
                        std::hint::black_box((users, grouped))
                    }),
                })
            }
        }
    };
}

fn connect_sqlite(t: &Target) -> Result<SqliteConnection, String> {
    let path = t.path.as_ref().ok_or("sqlite target has no path")?;
    // Same pragma set as the other contenders (raw_sqlx.rs D226); ORM_BENCH_SQLX_DEFAULTS=1 keeps SQLite's defaults.
    let mut conn =
        SqliteConnection::establish(&path.display().to_string()).map_err(|e| e.to_string())?;
    let pragmas: &[&str] = if std::env::var_os("ORM_BENCH_SQLX_DEFAULTS").is_none() {
        &[
            "PRAGMA foreign_keys = ON",
            "PRAGMA case_sensitive_like = ON",
            "PRAGMA journal_mode = WAL",
            "PRAGMA synchronous = NORMAL",
            "PRAGMA mmap_size = 134217728",
            "PRAGMA journal_size_limit = 67108864",
            "PRAGMA cache_size = 2000",
        ]
    } else {
        &["PRAGMA foreign_keys = ON"]
    };
    for pragma in pragmas {
        diesel::sql_query(*pragma)
            .execute(&mut conn)
            .map_err(|e| e.to_string())?;
    }
    Ok(conn)
}

contender!(SqliteBench, SqliteConnection, connect_sqlite);

#[cfg(feature = "diesel-postgres")]
fn connect_postgres(t: &Target) -> Result<PgConnection, String> {
    PgConnection::establish(&t.url).map_err(|e| e.to_string())
}
#[cfg(feature = "diesel-postgres")]
contender!(PostgresBench, PgConnection, connect_postgres);

pub enum Bench {
    Sqlite(SqliteBench),
    #[cfg(feature = "diesel-postgres")]
    Postgres(PostgresBench),
}

impl Bench {
    pub async fn connect(t: &Target) -> Result<Self, String> {
        match t.backend {
            Backend::Sqlite => Ok(Bench::Sqlite(SqliteBench::connect(t)?)),
            #[cfg(feature = "diesel-postgres")]
            Backend::Postgres => Ok(Bench::Postgres(PostgresBench::connect(t)?)),
            #[cfg(not(feature = "diesel-postgres"))]
            Backend::Postgres => {
                Err("skipped: built without the `diesel-postgres` feature (needs libpq)".into())
            }
        }
    }

    pub async fn pass(&mut self, op: usize, iters: usize) -> Result<f64, String> {
        match self {
            Bench::Sqlite(b) => b.pass(op, iters),
            #[cfg(feature = "diesel-postgres")]
            Bench::Postgres(b) => b.pass(op, iters),
        }
    }
}
