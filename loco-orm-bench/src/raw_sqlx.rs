//! The floor: hand-written SQL, `sqlx::FromRow`, one pool. Same statements an ORM has to send
//! (`INSERT .. RETURNING *`, `UPDATE .. RETURNING *`, one `IN` query for the eager load) and the
//! same result shapes, with nothing in between.

use std::collections::HashMap;

use crate::common::{users_sum, Backend, Sums, Target, POSTS_PER_USER, SEEDED_POSTS, USERS};
use crate::{timed, timed_then};

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct User {
    id: i64,
    name: String,
    email: String,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) struct Post {
    id: i64,
    user_id: i64,
    title: String,
    body: Option<String>,
    votes: i32,
}

/// Rows first, decode after: `sqlx::query_as(..).fetch_all` decodes inside the row stream, which on SQLite
/// ping-pongs with the worker thread per row and measured ~2x slower than fetching the rows and decoding
/// them from the buffer (D226 audit). A competent hand-written program that cares uses this form.
pub(crate) fn decode_all<R, T>(rows: &[R]) -> Result<Vec<T>, sqlx::Error>
where
    R: sqlx::Row,
    T: for<'r> sqlx::FromRow<'r, R>,
{
    rows.iter().map(T::from_row).collect()
}

pub(crate) fn decode_one<R, T>(row: &R) -> Result<T, sqlx::Error>
where
    R: sqlx::Row,
    T: for<'r> sqlx::FromRow<'r, R>,
{
    T::from_row(row)
}

fn sums(posts: &[Post]) -> Sums {
    let mut t = Sums::default();
    for x in posts {
        t.add(x.id, x.user_id, &x.title, x.body.as_deref(), x.votes);
    }
    t
}

/// The SQL this contender sends for operation `op` (D226 audit; the IN list is shown with 3 marks).
pub fn sql_of(backend: Backend, op: usize) -> Vec<String> {
    let cols = "id, user_id, title, body, votes";
    let pg = backend == Backend::Postgres;
    let (p1, p2) = if pg { ("$1", "$2") } else { ("?1", "?2") };
    match op {
        0 => vec![format!("SELECT {cols} FROM bench_posts WHERE id = {p1}")],
        1 => vec![format!(
            "SELECT {cols} FROM bench_posts ORDER BY id LIMIT 100"
        )],
        2 => vec![format!(
            "INSERT INTO bench_posts (user_id, title) VALUES ({p1}, {p2}) RETURNING {cols}"
        )],
        3 => vec![format!(
            "UPDATE bench_posts SET title = {p1} WHERE id = {p2} RETURNING {cols}"
        )],
        _ => vec![
            "SELECT id, name, email FROM bench_users ORDER BY id LIMIT 100".to_owned(),
            if pg {
                format!("SELECT {cols} FROM bench_posts WHERE user_id = ANY($1) ORDER BY id")
            } else {
                format!("SELECT {cols} FROM bench_posts WHERE user_id IN (?,?,?, ... 100 marks) ORDER BY id")
            },
        ],
    }
}

/// `FromRow` by hand, decoding by column position and without the per-value type check
/// (`try_get_unchecked`, what loco-orm's driver does too): what the floor costs when nothing looks up a
/// column by name. (`#[derive(FromRow)]` decodes by name, which is measurably slower.)
macro_rules! from_row {
    ($row:ty) => {
        impl<'r> sqlx::FromRow<'r, $row> for User {
            fn from_row(row: &'r $row) -> Result<Self, sqlx::Error> {
                use sqlx::Row as _;
                Ok(User {
                    id: row.try_get_unchecked(0)?,
                    name: row.try_get_unchecked(1)?,
                    email: row.try_get_unchecked(2)?,
                })
            }
        }
        impl<'r> sqlx::FromRow<'r, $row> for Post {
            fn from_row(row: &'r $row) -> Result<Self, sqlx::Error> {
                use sqlx::Row as _;
                Ok(Post {
                    id: row.try_get_unchecked(0)?,
                    user_id: row.try_get_unchecked(1)?,
                    title: row.try_get_unchecked(2)?,
                    body: row.try_get_unchecked(3)?,
                    votes: row.try_get_unchecked(4)?,
                })
            }
        }
    };
}
from_row!(sqlx::sqlite::SqliteRow);
from_row!(sqlx::postgres::PgRow);

/// The two dialects differ only in placeholders and in how the `IN` list is bound; the macro
/// stamps the same benchmark body out for each pool type.
macro_rules! contender {
    ($name:ident, $pool:ty, $connect:ident, $find:literal, $insert:literal, $update:literal, $in_list:ident) => {
        pub struct $name {
            pool: $pool,
            n: u64,
        }

        impl $name {
            async fn connect(t: &Target) -> Result<Self, String> {
                Ok($name { pool: $connect(t).await.map_err(|e| e.to_string())?, n: 0 })
            }

            async fn pass(&mut self, op: usize, iters: usize) -> Result<f64, String> {
                let e = |e: sqlx::Error| e.to_string();
                let pool = &self.pool;
                let sink = USERS as i64 + 1;
                Ok(match op {
                    0 => timed!(iters, |i| {
                        let id = (i % SEEDED_POSTS as usize) as i64 + 1;
                        let post: Post = decode_one(&sqlx::query($find).bind(id).fetch_one(pool).await.map_err(e)?).map_err(e)?;
                        assert_eq!(post.id, id);
                        std::hint::black_box(post)
                    }),
                    1 => timed_then!(iters, |_i| {
                        let posts: Vec<Post> = decode_all(
                            &sqlx::query("SELECT id, user_id, title, body, votes FROM bench_posts ORDER BY id LIMIT 100")
                                .fetch_all(pool)
                                .await
                                .map_err(e)?,
                        )
                        .map_err(e)?;
                        // reason: the seeded list is 100 rows; a pass that read fewer would time the wrong work.
                        assert_eq!(posts.len(), 100);
                        assert_eq!(posts[0].id, 1);
                        std::hint::black_box(posts)
                    }, |posts| {
                        sums(&posts).assert_seeded(100, posts.first().map(|p| p.title.as_str()));
                    }),
                    2 => timed!(iters, |i| {
                        let post: Post = decode_one(&sqlx::query($insert).bind(sink).bind(format!("new {i}")).fetch_one(pool).await.map_err(e)?).map_err(e)?;
                        assert!(post.id > SEEDED_POSTS);
                        std::hint::black_box(post)
                    }),
                    3 => timed!(iters, |_i| {
                        self.n += 1;
                        let title = format!("t{}", self.n);
                        let post: Post = decode_one(&sqlx::query($update).bind(&title).bind(1_i64).fetch_one(pool).await.map_err(e)?).map_err(e)?;
                        assert_eq!(post.title, title);
                        std::hint::black_box(post)
                    }),
                    _ => timed_then!(iters, |_i| {
                        let users: Vec<User> = decode_all(
                            &sqlx::query("SELECT id, name, email FROM bench_users ORDER BY id LIMIT 100")
                                .fetch_all(pool)
                                .await
                                .map_err(e)?,
                        )
                        .map_err(e)?;
                        let ids: Vec<i64> = users.iter().map(|u| u.id).collect();
                        let posts: Vec<Post> = $in_list(pool, &ids).await.map_err(e)?;
                        let mut by_user: HashMap<i64, Vec<Post>> = HashMap::new();
                        for post in posts {
                            by_user.entry(post.user_id).or_default().push(post);
                        }
                        let loaded: Vec<(User, Vec<Post>)> = users
                            .into_iter()
                            .map(|u| {
                                let p = by_user.remove(&u.id).unwrap_or_default();
                                (u, p)
                            })
                            .collect();
                        assert_eq!(loaded.len(), USERS);
                        assert_eq!(loaded.iter().map(|(_, p)| p.len()).sum::<usize>(), USERS * POSTS_PER_USER);
                        std::hint::black_box(loaded)
                    }, |loaded| {
                        assert!(loaded.iter().all(|(u, p)| p.len() == POSTS_PER_USER && p.iter().all(|x| x.user_id == u.id)));
                        assert_eq!(loaded.iter().map(|(u, _)| u.id + u.name.len() as i64 + u.email.len() as i64).sum::<i64>(), users_sum());
                        let all: Vec<&Post> = loaded.iter().flat_map(|(_, p)| p.iter()).collect();
                        let mut t = Sums::default();
                        for x in &all { t.add(x.id, x.user_id, &x.title, x.body.as_deref(), x.votes); }
                        t.assert_seeded(SEEDED_POSTS, all.iter().find(|x| x.id == 1).map(|x| x.title.as_str()));
                    }),
                })
            }
        }
    };
}

async fn sqlite_pool(t: &Target) -> Result<sqlx::SqlitePool, sqlx::Error> {
    sqlite_pool_sized(t, None).await
}

/// [`sqlite_pool`] with `max` connections (sqlx's default when `None`).
pub(crate) async fn sqlite_pool_sized(
    t: &Target,
    max: Option<u32>,
) -> Result<sqlx::SqlitePool, sqlx::Error> {
    use sqlx::sqlite::SqliteConnectOptions;
    use std::str::FromStr;
    let mut o = SqliteConnectOptions::from_str(&t.url)?;
    // Same connection settings loco-orm applies (driver/sqlite.rs: Rails 8 pragmas, row buffer
    // 50), so the ratio measures the ORM layer and not a tuning difference. D226.
    // ORM_BENCH_SQLX_DEFAULTS=1 keeps sqlx's own defaults (synchronous=FULL, row buffer 10).
    if std::env::var_os("ORM_BENCH_SQLX_DEFAULTS").is_none() {
        o = o
            .foreign_keys(true)
            .row_buffer_size(50)
            .pragma("case_sensitive_like", "ON")
            .pragma("journal_mode", "WAL")
            .pragma("synchronous", "NORMAL")
            .pragma("mmap_size", "134217728")
            .pragma("journal_size_limit", "67108864")
            .pragma("cache_size", "2000");
    }
    let mut pool = sqlx::sqlite::SqlitePoolOptions::new();
    if let Some(max) = max {
        pool = pool.max_connections(max);
    }
    // loco-orm pings an idle-for-a-while connection only (driver::VERIFY_AFTER_IDLE); sqlx pings
    // on every acquire by default, a worker-thread round trip per call. Same policy for both.
    let pool = if std::env::var_os("ORM_BENCH_SQLX_DEFAULTS").is_none() {
        pool.test_before_acquire(false)
    } else {
        pool
    };
    pool.connect_with(o).await
}

async fn postgres_pool(t: &Target) -> Result<sqlx::PgPool, sqlx::Error> {
    postgres_pool_sized(t, None).await
}

/// [`postgres_pool`] with `max` connections (sqlx's default when `None`).
pub(crate) async fn postgres_pool_sized(
    t: &Target,
    max: Option<u32>,
) -> Result<sqlx::PgPool, sqlx::Error> {
    let mut pool = sqlx::postgres::PgPoolOptions::new();
    if let Some(max) = max {
        pool = pool.max_connections(max);
    }
    let pool = if std::env::var_os("ORM_BENCH_SQLX_DEFAULTS").is_none() {
        pool.test_before_acquire(false)
    } else {
        pool
    };
    pool.connect(&t.url).await
}

async fn sqlite_in(pool: &sqlx::SqlitePool, ids: &[i64]) -> Result<Vec<Post>, sqlx::Error> {
    let marks = vec!["?"; ids.len()].join(",");
    let sql = format!("SELECT id, user_id, title, body, votes FROM bench_posts WHERE user_id IN ({marks}) ORDER BY id");
    let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
    for id in ids {
        q = q.bind(*id);
    }
    decode_all(&q.fetch_all(pool).await?)
}

async fn postgres_in(pool: &sqlx::PgPool, ids: &[i64]) -> Result<Vec<Post>, sqlx::Error> {
    decode_all(
        &sqlx::query("SELECT id, user_id, title, body, votes FROM bench_posts WHERE user_id = ANY($1) ORDER BY id")
            .bind(ids)
            .fetch_all(pool)
            .await?,
    )
}

contender!(
    SqliteBench,
    sqlx::SqlitePool,
    sqlite_pool,
    "SELECT id, user_id, title, body, votes FROM bench_posts WHERE id = ?1",
    "INSERT INTO bench_posts (user_id, title) VALUES (?1, ?2) RETURNING id, user_id, title, body, votes",
    "UPDATE bench_posts SET title = ?1 WHERE id = ?2 RETURNING id, user_id, title, body, votes",
    sqlite_in
);
contender!(
    PostgresBench,
    sqlx::PgPool,
    postgres_pool,
    "SELECT id, user_id, title, body, votes FROM bench_posts WHERE id = $1",
    "INSERT INTO bench_posts (user_id, title) VALUES ($1, $2) RETURNING id, user_id, title, body, votes",
    "UPDATE bench_posts SET title = $1 WHERE id = $2 RETURNING id, user_id, title, body, votes",
    postgres_in
);

pub enum Bench {
    Sqlite(SqliteBench),
    Postgres(PostgresBench),
}

impl Bench {
    pub async fn connect(t: &Target) -> Result<Self, String> {
        Ok(match t.backend {
            Backend::Sqlite => Bench::Sqlite(SqliteBench::connect(t).await?),
            Backend::Postgres => Bench::Postgres(PostgresBench::connect(t).await?),
        })
    }

    pub async fn pass(&mut self, op: usize, iters: usize) -> Result<f64, String> {
        match self {
            Bench::Sqlite(b) => b.pass(op, iters).await,
            Bench::Postgres(b) => b.pass(op, iters).await,
        }
    }
}
