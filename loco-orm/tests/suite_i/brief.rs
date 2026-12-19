//! The BRIEF scenario (research/orm-eval): the same ten steps every evaluated ORM
//! runs. It runs on SQLite always and on Postgres when `ORM_PG_URL` is set, and the
//! ten values are compared with the `ActiveRecord` reference output, loaded from
//! `research/orm-eval/activerecord/out.json`. No expected value is typed here; the
//! reference's `"sql"` key is a log and is not compared.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use std::fmt;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{raw, ConnectOptions, FixedClock};
use serde_json::{json, Value as Doc};

#[model]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub email: String,
    pub name: String,
    pub created_at: Timestamp,
}

#[model]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i32,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

// TODO(spec §10): the schema is plain DDL until the migration builder exists.
const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE, \
     name TEXT NOT NULL, created_at TEXT NOT NULL)",
    "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     user_id INTEGER NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT, \
     votes INTEGER NOT NULL DEFAULT 0, published_at TEXT, created_at TEXT NOT NULL, \
     updated_at TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS posts CASCADE",
    "DROP TABLE IF EXISTS users CASCADE",
    "CREATE TABLE users (id bigserial PRIMARY KEY, email text NOT NULL UNIQUE, \
     name text NOT NULL, created_at timestamptz NOT NULL)",
    "CREATE TABLE posts (id bigserial PRIMARY KEY, \
     user_id bigint NOT NULL REFERENCES users(id), title text NOT NULL, body text, \
     votes integer NOT NULL DEFAULT 0, published_at timestamptz, \
     created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
];

/// The application error of the scenario: the ORM's error, or the deliberate one.
#[derive(Debug)]
enum AppError {
    Orm(Error),
    Deliberate(String),
}

impl From<Error> for AppError {
    fn from(error: Error) -> Self {
        Self::Orm(error)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Orm(error) => error.fmt(f),
            Self::Deliberate(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for AppError {}

type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn at(text: &str) -> Timestamp {
    match text.parse::<Timestamp>() {
        Ok(at) => at,
        Err(error) => panic!("bad timestamp literal `{text}`: {error}"),
    }
}

async fn scenario(db: &Db, ddl: &[&str]) -> Result<Doc> {
    // 1. migrate
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let migrate = "ok";

    // 2. seed
    let alice = User::new()
        .set(User::email, "alice@x.test")
        .set(User::name, "alice")
        .create()
        .on(db)
        .await?;
    let bob = User::new()
        .set(User::email, "bob@x.test")
        .set(User::name, "bob")
        .create()
        .on(db)
        .await?;
    let a1 = Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A1")
        .set(Post::body, "b")
        .set(Post::votes, 5)
        .set(Post::published_at, at("2026-01-01T00:00:00Z"))
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A2")
        .set(Post::votes, 20)
        .set(Post::published_at, at("2026-02-01T00:00:00Z"))
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A3")
        .set(Post::body, "b")
        .set(Post::votes, 30)
        .create()
        .on(db)
        .await?;
    Post::new()
        .set(Post::user_id, bob.id)
        .set(Post::title, "B1")
        .set(Post::votes, 15)
        .set(Post::published_at, at("2026-03-01T00:00:00Z"))
        .create()
        .on(db)
        .await?;
    let seed = json!({
        "users": User::count().on(db).await?,
        "posts": Post::count().on(db).await?,
    });

    // 3. find
    let by_pk = User::find(alice.id).on(db).await?;
    let by_email = User::find_by(User::email.eq("bob@x.test"))
        .on(db)
        .await?
        .ok_or(Error::not_found("User"))?;
    let find = json!({ "by_pk": by_pk.email, "by_email": by_email.email });

    // 4. filter
    let filtered = Post::filter(Post::votes.gt(10) & Post::published_at.is_not_null())
        .order(Post::published_at.desc())
        .limit(10)
        .all()
        .on(db)
        .await?;
    let filter: Vec<&str> = filtered.iter().map(|p| p.title.as_str()).collect();

    // 5. update
    let a1 = a1
        .change()
        .set(Post::title, "A1-edited")
        .update()
        .on(db)
        .await?;
    let update = Post::find(a1.id).on(db).await?.title;

    // 6. eager loading, both directions
    let users = User::query()
        .includes(User::posts.order(Post::id))
        .order(User::id)
        .all()
        .on(db)
        .await?;
    let users_with_posts: Vec<Doc> = users
        .iter()
        .map(|u| {
            let titles: Vec<&str> = u.posts().iter().map(|p| p.title.as_str()).collect();
            json!({ "email": u.email, "posts": titles })
        })
        .collect();
    let posts = Post::query()
        .includes(Post::user)
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    let posts_with_user: Vec<Doc> = posts
        .iter()
        .map(|p| json!({ "title": p.title, "email": p.user().email }))
        .collect();
    let eager = json!({ "users_with_posts": users_with_posts, "posts_with_user": posts_with_user });

    // 7. count per user
    let counts: Vec<(String, i64)> = User::query()
        .left_joins(User::posts)
        .group((User::id, User::email))
        .select((User::email, count_of(Post::id)))
        .order(User::id)
        .all()
        .on(db)
        .await?;
    let mut count = serde_json::Map::new();
    for (email, n) in counts {
        count.insert(email, json!(n));
    }

    // 8. paginate
    let page = Post::query().order(Post::id).paginate(2, 2).on(db).await?;
    let page_titles: Vec<&str> = page.items.iter().map(|p| p.title.as_str()).collect();
    let paginate = json!({ "titles": page_titles, "total": page.total_items });

    // 9. transaction that fails: nothing it wrote may remain
    let outcome: std::result::Result<(), AppError> = db
        .transaction(async |tx| {
            let carol = User::new()
                .set(User::email, "carol@x.test")
                .set(User::name, "carol")
                .create()
                .on(tx)
                .await?;
            Post::new()
                .set(Post::user_id, carol.id)
                .set(Post::title, "C1")
                .create()
                .on(tx)
                .await?;
            Err(AppError::Deliberate("deliberate failure".to_string()))
        })
        .await;
    let error = match outcome {
        Ok(()) => String::new(),
        Err(error) => error.to_string(),
    };
    let txn = json!({
        "error": error,
        "carol_rows": User::filter(User::email.eq("carol@x.test")).count().on(db).await?,
        "c1_rows": Post::filter(Post::title.eq("C1")).count().on(db).await?,
    });

    // 10. delete
    let b1 = Post::find_by(Post::title.eq("B1"))
        .on(db)
        .await?
        .ok_or(Error::not_found("Post"))?;
    b1.destroy().on(db).await?;
    let delete = Post::count().on(db).await?;

    Ok(json!({
        "migrate": migrate,
        "seed": seed,
        "find": find,
        "filter": filter,
        "update": update,
        "eager": eager,
        "count": Doc::Object(count),
        "paginate": paginate,
        "txn": txn,
        "delete": delete,
    }))
}

fn reference() -> Outcome<Doc> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../research/orm-eval/activerecord/out.json"
    );
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?;
    Ok(serde_json::from_str(&text)?)
}

fn compare(actual: &Doc, label: &str) -> Outcome<()> {
    let expected = reference()?;
    let expected = expected
        .as_object()
        .ok_or("the reference output is not a JSON object")?;
    let actual = actual
        .as_object()
        .ok_or("the scenario output is not a JSON object")?;

    let mut compared = 0;
    let mut mismatches = Vec::new();
    for (key, want) in expected {
        if key == "sql" {
            continue;
        }
        compared += 1;
        match actual.get(key) {
            Some(got) if got == want => {}
            Some(got) => mismatches.push(format!("{key}: got {got}, reference {want}")),
            None => mismatches.push(format!("{key}: missing, reference {want}")),
        }
    }
    for key in actual.keys() {
        if !expected.contains_key(key) {
            mismatches.push(format!("{key}: not in the reference"));
        }
    }
    assert_eq!(
        compared, 10,
        "{label}: the reference should hold ten values"
    );
    assert!(mismatches.is_empty(), "{label}:\n{}", mismatches.join("\n"));
    Ok(())
}

async fn connect(url: &str) -> Result<Db> {
    let options = ConnectOptions::new(url).clock(FixedClock(at("2026-01-01T00:00:00Z")));
    Db::connect_with(options).await
}

#[tokio::test]
async fn brief_on_sqlite() -> Outcome<()> {
    let db = connect("sqlite::memory:").await?;
    let actual = scenario(&db, &SQLITE_DDL).await?;
    compare(&actual, "sqlite")
}

#[tokio::test]
async fn brief_on_postgres() -> Outcome<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("brief: ORM_PG_URL is not set, the Postgres run is skipped");
        return Ok(());
    };
    let db = connect(&url).await?;
    let actual = scenario(&db, &POSTGRES_DDL).await?;
    compare(&actual, "postgres")
}
