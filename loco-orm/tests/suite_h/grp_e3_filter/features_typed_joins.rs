//! Feature `typed_joins` (KPI 7): a join selects columns of both tables and the row type
//! follows from them, as a tuple; a left join makes the other side's columns optional.
//! Guide: `querying.md` §13. SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;

#[model(table_name = "ftj_users")]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub email: String,
}

#[model(table_name = "ftj_posts")]
#[belongs_to(user: User)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub votes: i32,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ftj_users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL)",
    "CREATE TABLE ftj_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     user_id INTEGER NOT NULL REFERENCES ftj_users(id), title TEXT NOT NULL, votes INTEGER NOT NULL)",
];
const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ftj_posts",
    "DROP TABLE IF EXISTS ftj_users",
    "CREATE TABLE ftj_users (id bigserial PRIMARY KEY, email text NOT NULL)",
    "CREATE TABLE ftj_posts (id bigserial PRIMARY KEY, \
     user_id bigint NOT NULL REFERENCES ftj_users(id), title text NOT NULL, votes integer NOT NULL)",
];

async fn every_check(db: &Db) -> Result<()> {
    let alice = User::new()
        .set(User::email, "alice@x.test")
        .create()
        .on(db)
        .await?;
    let bob = User::new()
        .set(User::email, "bob@x.test")
        .create()
        .on(db)
        .await?;
    User::new()
        .set(User::email, "carol@x.test")
        .create()
        .on(db)
        .await?;
    for (user, title, votes) in [
        (alice.id, "A1", 5),
        (alice.id, "A2", 20),
        (bob.id, "B1", 15),
    ] {
        Post::new()
            .set(Post::user_id, user)
            .set(Post::title, title)
            .set(Post::votes, votes)
            .create()
            .on(db)
            .await?;
    }

    // Columns of both tables, in the order written; the type is a tuple of the column types.
    let rows: Vec<(String, String, i32)> = Post::query()
        .joins(Post::user)
        .filter(Post::votes.ge(15))
        .order(Post::id)
        .select((User::email, Post::title, Post::votes))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        rows,
        [
            ("alice@x.test".to_owned(), "A2".to_owned(), 20),
            ("bob@x.test".to_owned(), "B1".to_owned(), 15),
        ]
    );

    // A condition on the joined table, one column back.
    let titles: Vec<String> = Post::query()
        .joins(Post::user)
        .filter(User::email.eq("alice@x.test"))
        .order(Post::id)
        .select(Post::title)
        .all()
        .on(db)
        .await?;
    assert_eq!(titles, ["A1", "A2"]);

    // A left join: the other side's columns are `Option`, and a user without posts has `None`.
    let rows: Vec<(String, Option<String>)> = User::query()
        .left_joins(User::posts)
        .order((User::id, Post::id))
        .select((User::email, Post::title))
        .all()
        .on(db)
        .await?;
    assert_eq!(rows.len(), 4);
    assert_eq!(rows[0], ("alice@x.test".to_owned(), Some("A1".to_owned())));
    assert_eq!(rows[3], ("carol@x.test".to_owned(), None));

    // Grouped over the join: a typed aggregate next to a joined column.
    let totals: Vec<(String, i64)> = User::query()
        .joins(User::posts)
        .group(User::email)
        .select((User::email, count_of(Post::id)))
        .order(User::email)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        totals,
        [("alice@x.test".to_owned(), 2), ("bob@x.test".to_owned(), 1)]
    );
    Ok(())
}

#[tokio::test]
async fn joined_columns_select_as_typed_tuples() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    every_check(&db).await?;
    if let Ok(url) = crate::common::pg_test_url() {
        let db = Db::connect(&url).await?;
        for statement in POSTGRES_DDL {
            raw::execute(statement).run().on(&db).await?;
        }
        every_check(&db).await?;
        for statement in ["DROP TABLE ftj_posts", "DROP TABLE ftj_users"] {
            raw::execute(statement).run().on(&db).await?;
        }
    }
    Ok(())
}
