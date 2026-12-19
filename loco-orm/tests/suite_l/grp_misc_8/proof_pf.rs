//! Proof PF (PLAN §3): projections and grouped aggregates are typed. The row type of
//! a `select` follows from the expressions: `T`, `Option<T>` where the value can be
//! NULL (a nullable column, a left-joined table, an aggregate over no rows), or a
//! tuple of those. Every `let` below spells the type it gets.
//!
//! Primary design: `Projection<Scope, _>::Output`, computed by the trait system.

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
use loco_orm::sql::*;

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

struct Seeded {
    db: Db,
    alice: Id<User>,
    bob: Id<User>,
    carol: Id<User>,
}

async fn setup() -> Result<Seeded> {
    let db = Db::connect("sqlite::memory:").await?;
    // TODO(spec §10): replace with migrations once the schema builder exists.
    for ddl in [
        "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT NOT NULL UNIQUE)",
        "CREATE TABLE posts (id INTEGER PRIMARY KEY AUTOINCREMENT, \
         user_id INTEGER NOT NULL REFERENCES users(id), title TEXT NOT NULL, body TEXT, \
         votes INTEGER NOT NULL DEFAULT 0)",
    ] {
        raw::execute(ddl).run().on(&db).await?;
    }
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
    let carol = User::new()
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
        .set(Post::votes, 15)
        .create()
        .on(&db)
        .await?;
    Ok(Seeded {
        db,
        alice: alice.id,
        bob: bob.id,
        carol: carol.id,
    })
}

#[tokio::test]
async fn single_columns() -> Result<()> {
    let Seeded { db, alice, .. } = setup().await?;

    let titles: Vec<String> = Post::query()
        .order(Post::id)
        .select(Post::title)
        .all()
        .on(&db)
        .await?;
    assert_eq!(titles, ["A1", "A2", "A3", "B1"]);

    // A nullable column is an `Option`.
    let bodies: Vec<Option<String>> = Post::query()
        .order(Post::id)
        .select(Post::body)
        .all()
        .on(&db)
        .await?;
    assert_eq!(
        bodies,
        [Some("b".to_string()), None, Some("b".to_string()), None]
    );

    // A key column keeps its typed key.
    let owners: Vec<Id<User>> = Post::query()
        .select(Post::user_id)
        .distinct()
        .order(Post::user_id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(owners.len(), 2);
    assert_eq!(owners[0], alice);

    let first: Option<i32> = Post::query()
        .order(Post::votes.desc())
        .select(Post::votes)
        .first()
        .on(&db)
        .await?;
    assert_eq!(first, Some(30));
    Ok(())
}

#[tokio::test]
async fn tuples_across_a_join() -> Result<()> {
    let Seeded { db, .. } = setup().await?;

    let rows: Vec<(String, String, i32)> = Post::query()
        .joins(Post::user)
        .filter(Post::votes.ge(15))
        .order(Post::id)
        .select((User::email, Post::title, Post::votes))
        .all()
        .on(&db)
        .await?;
    assert_eq!(
        rows,
        [
            ("alice@x.test".to_string(), "A2".to_string(), 20),
            ("alice@x.test".to_string(), "A3".to_string(), 30),
            ("bob@x.test".to_string(), "B1".to_string(), 15),
        ]
    );

    // A left join makes every column of the joined table optional, NOT NULL or not.
    let rows: Vec<(String, Option<String>)> = User::query()
        .left_joins(User::posts)
        .order((User::id, Post::id))
        .select((User::email, Post::title))
        .all()
        .on(&db)
        .await?;
    assert_eq!(rows.len(), 5);
    assert_eq!(
        rows[0],
        ("alice@x.test".to_string(), Some("A1".to_string()))
    );
    assert_eq!(rows[4], ("carol@x.test".to_string(), None));
    Ok(())
}

#[tokio::test]
async fn grouped_counts() -> Result<()> {
    let Seeded {
        db,
        alice,
        bob,
        carol,
    } = setup().await?;

    // The shape PLAN names: a typed key and a count per group.
    let per_user: Vec<(Id<User>, i64)> = Post::query()
        .group(Post::user_id)
        .select((Post::user_id, count()))
        .order(Post::user_id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(per_user, [(alice, 3), (bob, 1)]);

    // HAVING takes a condition over the groups.
    let busy: Vec<(Id<User>, i64)> = Post::query()
        .group(Post::user_id)
        .having(count().gt(1))
        .select((Post::user_id, count()))
        .all()
        .on(&db)
        .await?;
    assert_eq!(busy, [(alice, 3)]);

    // Users without posts are kept by the left join and count zero.
    let with_zero: Vec<(Id<User>, String, i64)> = User::query()
        .left_joins(User::posts)
        .group((User::id, User::email))
        .select((User::id, User::email, count_of(Post::id)))
        .order(User::id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(
        with_zero,
        [
            (alice, "alice@x.test".to_string(), 3),
            (bob, "bob@x.test".to_string(), 1),
            (carol, "carol@x.test".to_string(), 0),
        ]
    );

    // A filter applies before grouping.
    let popular: Vec<(Id<User>, i64)> = Post::filter(Post::votes.gt(10))
        .group(Post::user_id)
        .select((Post::user_id, count()))
        .order(Post::user_id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(popular, [(alice, 2), (bob, 1)]);
    Ok(())
}

#[tokio::test]
async fn aggregates() -> Result<()> {
    let Seeded { db, alice, bob, .. } = setup().await?;

    // SUM of an `i32` column widens to `i64`; MAX and MIN keep the column type; AVG
    // is `f64`. All three are optional: an aggregate over no rows is NULL.
    let stats: Vec<(Id<User>, Option<i64>, Option<i32>, Option<i32>, Option<f64>)> = Post::query()
        .group(Post::user_id)
        .select((
            Post::user_id,
            sum(Post::votes),
            max(Post::votes),
            min(Post::votes),
            avg(Post::votes),
        ))
        .order(Post::user_id)
        .all()
        .on(&db)
        .await?;
    assert_eq!(stats.len(), 2);
    let (user, total, highest, lowest, mean) = stats[0];
    assert_eq!(
        (user, total, highest, lowest),
        (alice, Some(55), Some(30), Some(5))
    );
    assert!(
        mean.is_some_and(|m| (m - 55.0 / 3.0).abs() < 1e-9),
        "got {mean:?}"
    );
    assert_eq!((stats[1].0, stats[1].1), (bob, Some(15)));

    // Whole-table aggregates read one row.
    let total: i64 = Post::query().select(count()).one().on(&db).await?;
    assert_eq!(total, 4);
    let (bodies, authors): (i64, i64) = Post::query()
        .select((count_of(Post::body), count_distinct(Post::user_id)))
        .one()
        .on(&db)
        .await?;
    assert_eq!((bodies, authors), (2, 2));

    let nothing: Option<i64> = Post::filter(Post::votes.gt(1000))
        .select(sum(Post::votes))
        .one()
        .on(&db)
        .await?;
    assert_eq!(nothing, None);
    Ok(())
}

#[tokio::test]
async fn computed_expressions() -> Result<()> {
    let Seeded { db, .. } = setup().await?;

    // Arithmetic keeps the column type.
    let bumped: Vec<i32> = Post::query()
        .order(Post::id)
        .select(Post::votes + 1)
        .all()
        .on(&db)
        .await?;
    assert_eq!(bumped, [6, 21, 31, 16]);

    // Functions keep the nullability of their argument.
    let shouted: Vec<(String, i64)> = Post::query()
        .order(Post::id)
        .limit(2)
        .select((lower(Post::title), length(Post::title)))
        .all()
        .on(&db)
        .await?;
    assert_eq!(shouted, [("a1".to_string(), 2), ("a2".to_string(), 2)]);
    let bodies: Vec<Option<String>> = Post::query()
        .order(Post::id)
        .limit(2)
        .select(upper(Post::body))
        .all()
        .on(&db)
        .await?;
    assert_eq!(bodies, [Some("B".to_string()), None]);

    // COALESCE removes the `Option`.
    let filled: Vec<String> = Post::query()
        .order(Post::id)
        .select(coalesce(Post::body, "(none)"))
        .all()
        .on(&db)
        .await?;
    assert_eq!(filled, ["b", "(none)", "b", "(none)"]);

    let distinct: Vec<Option<String>> = Post::query()
        .select(Post::body)
        .distinct()
        .order(Post::body)
        .all()
        .on(&db)
        .await?;
    assert_eq!(distinct.len(), 2);
    Ok(())
}
