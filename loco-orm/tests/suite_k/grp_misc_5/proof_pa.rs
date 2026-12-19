//! Proof PA (PLAN §3): a condition carries the tables it reads in its type, so one
//! condition value is reusable in every query whose scope contains those tables —
//! the model's own query, a joined query from either side, a relation condition and
//! a filtered preload. The reject half lives in `tests/ui/p3_*.rs`.
//!
//! Primary design: `Cond<S>` checked by `Within<Scope, _>` at `filter`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub email: String,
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
}

// Reusable conditions: plain functions returning a typed condition.
fn popular() -> Cond<Post> {
    Post::votes.gt(10)
}

fn has_body() -> Cond<Post> {
    Post::body.is_not_null()
}

fn alice() -> Cond<User> {
    User::email.eq("alice@x.test")
}

async fn setup() -> Result<Db> {
    let db = Db::connect("sqlite::memory:").await?;
    // TODO(spec §10): replace with a migration once the schema builder exists.
    raw::execute(
        "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE)",
    )
    .run()
    .on(&db)
    .await?;
    raw::execute(
        "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         user_id INTEGER NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT, \
         votes INTEGER NOT NULL DEFAULT 0)",
    )
    .run()
    .on(&db)
    .await?;
    let alice = User::new()
        .set(User::email, "alice@x.test")
        .create()
        .on(&db)
        .await?;
    let bob = User::new()
        .set(User::email, "bob@x.test")
        .create()
        .on(&db)
        .await?;
    User::new()
        .set(User::email, "carol@x.test")
        .create()
        .on(&db)
        .await?;
    Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A1")
        .set(Post::body, "b")
        .set(Post::votes, 5)
        .create()
        .on(&db)
        .await?;
    Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A2")
        .set(Post::votes, 20)
        .create()
        .on(&db)
        .await?;
    Post::new()
        .set(Post::user_id, alice.id)
        .set(Post::title, "A3")
        .set(Post::body, "b")
        .set(Post::votes, 30)
        .create()
        .on(&db)
        .await?;
    Post::new()
        .set(Post::user_id, bob.id)
        .set(Post::title, "B1")
        .set(Post::body, None)
        .set(Post::votes, 15)
        .create()
        .on(&db)
        .await?;
    Ok(db)
}

fn titles(posts: &[Post]) -> Vec<&str> {
    posts.iter().map(|p| p.title.as_str()).collect()
}

fn emails(users: &[User]) -> Vec<&str> {
    users.iter().map(|u| u.email.as_str()).collect()
}

#[tokio::test]
async fn condition_on_its_own_model() -> Result<()> {
    let db = setup().await?;

    let posts = Post::filter(popular())
        .order(Post::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A2", "A3", "B1"]);

    // The three ways to combine conditions of one scope.
    let posts = Post::filter(popular() & has_body()).all().on(&db).await?;
    assert_eq!(titles(&posts), ["A3"]);
    let posts = Post::filter(popular() & has_body()).all().on(&db).await?;
    assert_eq!(titles(&posts), ["A3"]);
    let posts = Post::filter(popular())
        .filter(has_body())
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A3"]);

    let posts = Post::filter(!popular() | has_body())
        .order(Post::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A1", "A3"]);

    // An optional condition: `None` filters nothing.
    let only_popular: Option<Cond<Post>> = None;
    assert_eq!(Post::query().filter(only_popular).count().on(&db).await?, 4);
    let only_popular = Some(popular());
    assert_eq!(Post::query().filter(only_popular).count().on(&db).await?, 3);
    Ok(())
}

#[tokio::test]
async fn condition_in_a_joined_scope() -> Result<()> {
    let db = setup().await?;

    // Scope (Post, User): both conditions type-check, separately and combined.
    let posts = Post::query()
        .joins(Post::user)
        .filter(popular())
        .filter(alice())
        .order(Post::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A2", "A3"]);

    let posts = Post::query()
        .joins(Post::user)
        .filter(popular() & alice())
        .order(Post::votes.desc())
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A3", "A2"]);

    let posts = Post::query()
        .joins(Post::user)
        .filter(has_body() | !alice())
        .order((User::email, Post::id))
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A1", "A3", "B1"]);

    // The same two conditions from the other side: scope (User, Post).
    let users = User::query()
        .joins(User::posts)
        .filter(popular())
        .distinct()
        .order(User::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(emails(&users), ["alice@x.test", "bob@x.test"]);

    let users = User::query()
        .joins(User::posts)
        .filter(alice() & has_body())
        .distinct()
        .all()
        .on(&db)
        .await?;
    assert_eq!(emails(&users), ["alice@x.test"]);
    Ok(())
}

#[tokio::test]
async fn condition_in_an_explicit_join() -> Result<()> {
    let db = setup().await?;

    // A column compared with a column of another table reads both tables.
    let link: Cond<(Post, User)> = Post::user_id.eq(User::id);
    let posts = Post::query()
        .join_on::<User, _, _>(link)
        .filter(alice())
        .filter(popular())
        .order(Post::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A2", "A3"]);

    // A left join keeps the rows without a match; the joined column can be tested.
    let users = User::query()
        .left_joins(User::posts)
        .filter(Post::id.is_null())
        .all()
        .on(&db)
        .await?;
    assert_eq!(emails(&users), ["carol@x.test"]);
    Ok(())
}

#[tokio::test]
async fn condition_through_a_relation() -> Result<()> {
    let db = setup().await?;

    // No join: the condition moves into an EXISTS over the relation.
    let users = User::filter(User::posts.any(popular()))
        .order(User::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(emails(&users), ["alice@x.test", "bob@x.test"]);

    let users = User::filter(User::posts.any(popular() & has_body()))
        .all()
        .on(&db)
        .await?;
    assert_eq!(emails(&users), ["alice@x.test"]);

    let users = User::filter(User::posts.missing()).all().on(&db).await?;
    assert_eq!(emails(&users), ["carol@x.test"]);

    let users = User::filter(User::posts.exists() & !alice())
        .all()
        .on(&db)
        .await?;
    assert_eq!(emails(&users), ["bob@x.test"]);

    // The record-level form of the same scope.
    let alice_row = User::find_by(alice())
        .on(&db)
        .await?
        .ok_or(Error::not_found("User"))?;
    let posts = alice_row
        .related(User::posts)
        .filter(popular())
        .order(Post::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles(&posts), ["A2", "A3"]);

    // And the filtered preload.
    let users = User::query()
        .includes(User::posts.filter(popular()).order(Post::id))
        .order(User::id)
        .all()
        .on(&db)
        .await?;
    let loaded: Vec<Vec<&str>> = users
        .iter()
        .map(|u| u.posts().iter().map(|p| p.title.as_str()).collect())
        .collect();
    assert_eq!(loaded, [vec!["A2", "A3"], vec!["B1"], vec![]]);
    Ok(())
}
