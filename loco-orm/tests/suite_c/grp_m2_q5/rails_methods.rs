//! Rails finder, calculation and record methods: `pluck` / `pick`, `second` .. `fifth`,
//! `second_to_last` / `third_to_last`, `take_n`, `calculate`, `destroy_all` / `destroy_by` /
//! `delete_by`, `increment` / `decrement` / `toggle` (and their `_or_fail` forms), `lock` and
//! `with_lock`. Each runs against SQLite always and Postgres when `ORM_PG_URL` is set, and checks
//! the statement it sends.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::*;
use loco_orm::Dialect;
use std::sync::{Arc, Mutex};

#[model(table_name = "rm_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub votes: i32,
    pub published: bool,
}

const SQLITE_DDL: [&str; 1] = [
    "CREATE TABLE rm_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, votes INTEGER NOT NULL, published BOOLEAN NOT NULL)",
];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS rm_posts",
    "CREATE TABLE rm_posts (id bigserial PRIMARY KEY, title text NOT NULL, votes integer NOT NULL, published boolean NOT NULL)",
];

const COLUMNS: &str =
    r#""rm_posts"."id", "rm_posts"."title", "rm_posts"."votes", "rm_posts"."published""#;

type Log = Arc<Mutex<Vec<String>>>;

/// The statement the last call sent.
fn sent(log: &Log) -> String {
    log.lock().unwrap().last().cloned().unwrap_or_default()
}

/// Every statement sent since the last `take`.
fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

/// `?` for SQLite, `$n` for Postgres, numbered in order.
fn ph(db: &Db, text: &str) -> String {
    if db.dialect() == Dialect::Sqlite {
        return text.to_owned();
    }
    let mut n = 0;
    text.chars()
        .map(|c| {
            if c == '?' {
                n += 1;
                format!("${n}")
            } else {
                c.to_string()
            }
        })
        .collect()
}

async fn seed(db: &Db) -> Result<()> {
    raw::execute("DELETE FROM rm_posts").run().on(db).await?;
    for (title, votes) in [("a", 1), ("b", 2), ("c", 3), ("d", 4), ("e", 5), ("f", 6)] {
        Post::new()
            .set(Post::title, title)
            .set(Post::votes, votes)
            .set(Post::published, false)
            .create()
            .on(db)
            .await?;
    }
    Ok(())
}

fn titles(rows: Vec<Post>) -> Vec<String> {
    rows.into_iter().map(|p| p.title).collect()
}

async fn checks(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&log);
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
    seed(db).await?;
    finders(db, &log).await?;
    calculations(db, &log).await?;
    counters(db, &log).await?;
    locks(db, &log).await?;
    destroys(db, &log).await
}

async fn finders(db: &Db, log: &Log) -> Result<()> {
    // `pluck` and `pick`: the selected column of every row, and of the first.
    take(log);
    let all = Post::query()
        .order(Post::id.asc())
        .pluck(Post::title)
        .on(db)
        .await?;
    assert_eq!(all, ["a", "b", "c", "d", "e", "f"]);
    assert_eq!(
        sent(log),
        r#"SELECT "rm_posts"."title" FROM "rm_posts" ORDER BY "rm_posts"."id" ASC"#
    );
    let first = Post::query()
        .filter(Post::votes.ge(3))
        .order(Post::id.asc())
        .pick(Post::title)
        .on(db)
        .await?;
    assert_eq!(first.as_deref(), Some("c"));
    assert_eq!(
        sent(log),
        ph(
            db,
            r#"SELECT "rm_posts"."title" FROM "rm_posts" WHERE "rm_posts"."votes" >= ? ORDER BY "rm_posts"."id" ASC LIMIT ?"#
        )
    );
    let pairs = Post::query()
        .filter(Post::votes.le(2))
        .order(Post::id.asc())
        .pluck((Post::title, Post::votes))
        .on(db)
        .await?;
    assert_eq!(pairs, [("a".to_owned(), 1), ("b".to_owned(), 2)]);
    assert!(Post::query()
        .filter(Post::votes.gt(99))
        .pick(Post::title)
        .on(db)
        .await?
        .is_none());

    // `second` .. `fifth` and `second_to_last` / `third_to_last`, by primary key.
    let nth = |p: Option<Post>| p.map(|p| p.title);
    assert_eq!(nth(Post::second().on(db).await?).as_deref(), Some("b"));
    assert_eq!(
        sent(log),
        ph(
            db,
            &format!(
                r#"SELECT {COLUMNS} FROM "rm_posts" ORDER BY "rm_posts"."id" ASC LIMIT ? OFFSET ?"#
            )
        )
    );
    assert_eq!(nth(Post::third().on(db).await?).as_deref(), Some("c"));
    assert_eq!(nth(Post::fourth().on(db).await?).as_deref(), Some("d"));
    assert_eq!(nth(Post::fifth().on(db).await?).as_deref(), Some("e"));
    assert_eq!(
        nth(Post::second_to_last().on(db).await?).as_deref(),
        Some("e")
    );
    assert_eq!(
        sent(log),
        ph(
            db,
            &format!(
                r#"SELECT {COLUMNS} FROM "rm_posts" ORDER BY "rm_posts"."id" DESC LIMIT ? OFFSET ?"#
            )
        )
    );
    assert_eq!(
        nth(Post::third_to_last().on(db).await?).as_deref(),
        Some("d")
    );
    // On a query: its own filter and order.
    let q = || Post::query().filter(Post::votes.le(3));
    assert_eq!(nth(q().second().on(db).await?).as_deref(), Some("b"));
    assert_eq!(nth(q().third().on(db).await?).as_deref(), Some("c"));
    assert!(q().fourth().on(db).await?.is_none());
    assert!(q().fifth().on(db).await?.is_none());
    assert_eq!(
        nth(q().second_to_last().on(db).await?).as_deref(),
        Some("b")
    );
    assert_eq!(nth(q().third_to_last().on(db).await?).as_deref(), Some("a"));
    let by_votes = Post::query().order(Post::votes.desc());
    assert_eq!(nth(by_votes.second().on(db).await?).as_deref(), Some("e"));

    // `take_n`: up to n rows, in no particular order, and no ORDER BY added.
    let some = Post::take_n(2).on(db).await?;
    assert_eq!(some.len(), 2);
    assert_eq!(
        sent(log),
        ph(db, &format!(r#"SELECT {COLUMNS} FROM "rm_posts" LIMIT ?"#))
    );
    let few = Post::query()
        .filter(Post::votes.le(2))
        .order(Post::id.asc())
        .take_n(5)
        .on(db)
        .await?;
    assert_eq!(titles(few), ["a", "b"]);
    // `n` replaces a limit already on the query, as Rails `limit(n)` does.
    assert_eq!(Post::query().limit(1).take_n(5).on(db).await?.len(), 5);
    assert_eq!(Post::query().limit(5).take_n(1).on(db).await?.len(), 1);
    Ok(())
}

async fn calculations(db: &Db, log: &Log) -> Result<()> {
    take(log);
    let total = Post::query().calculate(sum(Post::votes)).on(db).await?;
    assert_eq!(total, Some(21));
    if db.dialect() == Dialect::Sqlite {
        assert_eq!(
            sent(log),
            r#"SELECT CAST(SUM("rm_posts"."votes") AS BIGINT) FROM "rm_posts""#
        );
    } else {
        assert_eq!(
            sent(log),
            Post::query()
                .select(sum(Post::votes))
                .to_sql(db.dialect())?
        );
    }
    let n = Post::query()
        .filter(Post::votes.gt(4))
        .calculate(count())
        .on(db)
        .await?;
    assert_eq!(n, Some(2));
    let top = Post::query().calculate(max(Post::votes)).on(db).await?;
    assert_eq!(top, Some(6));
    let low = Post::query().calculate(min(Post::title)).on(db).await?;
    assert_eq!(low.as_deref(), Some("a"));
    // No matching row: SUM is NULL.
    let none = Post::query()
        .filter(Post::votes.gt(99))
        .calculate(sum(Post::votes))
        .on(db)
        .await?;
    assert_eq!(none, None);
    Ok(())
}

async fn counters(db: &Db, log: &Log) -> Result<()> {
    let post = Post::query()
        .filter(Post::title.eq("a"))
        .take_or_fail()
        .on(db)
        .await?;
    take(log);

    // In memory: a pending change, written with `update`.
    let up = post.increment(Post::votes, 10)?.update().on(db).await?;
    assert_eq!(up.votes, 11);
    let down = up.decrement(Post::votes, 1)?.update().on(db).await?;
    assert_eq!(down.votes, 10);
    let on = down.toggle(Post::published).update().on(db).await?;
    assert!(on.published);
    let off = on.toggle(Post::published).update().on(db).await?;
    assert!(!off.published);
    assert_eq!(Post::find(post.id).on(db).await?.votes, 10);
    // Out of range for the column is an error, not a wrap.
    assert!(off.increment(Post::votes, i64::from(i32::MAX)).is_err());
    assert!(off.decrement(Post::votes, i64::MIN).is_err());

    // `_or_fail`: one atomic UPDATE from the stored value, answered with the stored row.
    take(log);
    let stale = off.clone();
    let added = stale.increment_now(Post::votes, 5).on(db).await?;
    assert_eq!(added.votes, 15);
    let sql = take(log);
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert_eq!(
        sql[0],
        ph(
            db,
            r#"UPDATE "rm_posts" SET "votes" = COALESCE("rm_posts"."votes", ?) + ? WHERE "rm_posts"."id" = ? RETURNING "id", "title", "votes", "published""#
        )
    );
    // From the stored value, not the stale copy.
    let again = stale.increment_now(Post::votes, 5).on(db).await?;
    assert_eq!(again.votes, 20);
    let less = again.decrement_now(Post::votes, 20).on(db).await?;
    assert_eq!(less.votes, 0);
    let flipped = less.toggle_now(Post::published).on(db).await?;
    assert!(flipped.published);
    assert!(Post::find(post.id).on(db).await?.published);
    let back = flipped.toggle_now(Post::published).on(db).await?;
    assert!(!back.published);

    // A deleted row: the persisted forms fail.
    let gone = Post::new()
        .set(Post::title, "gone")
        .set(Post::votes, 0)
        .set(Post::published, false)
        .create()
        .on(db)
        .await?;
    let copy = gone.clone();
    gone.destroy().on(db).await?;
    assert!(copy.increment_now(Post::votes, 1).on(db).await.is_err());
    Ok(())
}

async fn locks(db: &Db, log: &Log) -> Result<()> {
    let post = Post::query()
        .filter(Post::title.eq("b"))
        .take_or_fail()
        .on(db)
        .await?;
    take(log);
    let tx = db.begin().await?;
    let locked = post.lock().on(&tx).await?;
    assert_eq!(locked.id, post.id);
    let select = take(log)
        .into_iter()
        .find(|s| s.starts_with("SELECT"))
        .unwrap();
    let expected = format!(r#"SELECT {COLUMNS} FROM "rm_posts" WHERE "rm_posts"."id" = ? LIMIT ?"#);
    if db.dialect() == Dialect::Postgres {
        assert_eq!(select, ph(db, &format!("{expected} FOR UPDATE")));
    } else {
        assert_eq!(select, expected);
    }
    tx.commit().await?;

    // `with_lock`: re-read in a transaction, commit on `Ok`.
    let votes = post
        .with_lock(async |tx, row: Post| -> Result<i32> {
            let next = row.votes + 100;
            row.change().set(Post::votes, next).update().on(tx).await?;
            Ok(next)
        })
        .on(db)
        .await?;
    assert_eq!(votes, 102);
    assert_eq!(Post::find(post.id).on(db).await?.votes, 102);
    // `Err` rolls back.
    let failed: Result<()> = post
        .with_lock(async |tx, row: Post| -> Result<()> {
            row.change().set(Post::votes, 0).update().on(tx).await?;
            Err(loco_orm::Error::Configuration("stop".into()))
        })
        .on(db)
        .await;
    assert!(failed.is_err());
    assert_eq!(Post::find(post.id).on(db).await?.votes, 102);
    Ok(())
}

async fn destroys(db: &Db, log: &Log) -> Result<()> {
    // `delete_by`: one DELETE, no callbacks, the number of rows.
    take(log);
    let n = Post::delete_by(Post::title.eq("f")).on(db).await?;
    assert_eq!(n, 1);
    assert_eq!(
        sent(log),
        ph(db, r#"DELETE FROM "rm_posts" WHERE "rm_posts"."title" = ?"#)
    );
    let n = Post::query()
        .filter(Post::votes.gt(99))
        .delete_by(Post::title.eq("e"))
        .on(db)
        .await?;
    assert_eq!(n, 0);

    // `destroy_by`: load the matching rows, then delete each one as a record.
    take(log);
    let gone = Post::destroy_by(Post::title.eq("e")).on(db).await?;
    assert_eq!(titles(gone), ["e"]);
    let sql = take(log);
    assert_eq!(
        sql.first().map(String::as_str),
        Some(
            ph(
                db,
                &format!(r#"SELECT {COLUMNS} FROM "rm_posts" WHERE "rm_posts"."title" = ?"#)
            )
            .as_str()
        )
    );
    assert!(sql
        .iter()
        .any(|s| s.starts_with(r#"DELETE FROM "rm_posts""#)));
    assert!(Post::query()
        .filter(Post::title.eq("e"))
        .first()
        .on(db)
        .await?
        .is_none());

    // On a query.
    let low = Post::query()
        .filter(Post::votes.le(3))
        .order(Post::id.asc())
        .destroy_all()
        .on(db)
        .await?;
    // "a" is at 0 votes after the counter checks.
    assert_eq!(titles(low), ["a", "c"]);
    let left = Post::query()
        .order(Post::id.asc())
        .pluck(Post::title)
        .on(db)
        .await?;
    assert_eq!(left, ["b", "d"]);

    // `destroy_all` on the model: every row, one DELETE each.
    take(log);
    let all = Post::destroy_all().on(db).await?;
    assert_eq!(all.len(), 2);
    let sql = take(log);
    assert_eq!(
        sql.iter()
            .filter(|s| s.starts_with(r#"DELETE FROM "rm_posts""#))
            .count(),
        2
    );
    assert_eq!(Post::count().on(db).await?, 0);
    Ok(())
}

#[test]
fn sql_snapshots() {
    let pluck = Post::query()
        .filter(Post::published.eq(true))
        .select(Post::title)
        .to_sql(Dialect::Postgres)
        .unwrap();
    assert_eq!(
        pluck,
        r#"SELECT "rm_posts"."title" FROM "rm_posts" WHERE "rm_posts"."published" = $1"#
    );
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    checks(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("rails_methods: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    checks(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE rm_posts").run().on(&db).await?;
    Ok(())
}
