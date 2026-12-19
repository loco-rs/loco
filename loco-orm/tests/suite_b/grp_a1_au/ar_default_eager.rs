//! Unit AR (D1340): `default_eager_load = [rel]`, Rails `default_scope { includes(:author).references(:author) }`:
//! every `Model::query()` reads the association from its own `LEFT JOIN`, so the rows carry the
//! accessor with no second statement. SQL per dialect and rows on SQLite and (with `ORM_PG_URL`)
//! Postgres. `docs/guide/querying.md` §356 is `guide_default_eager`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "de_authors", default_eager_load = [posts])]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub active: bool,
}

#[model(table_name = "de_posts", default_eager_load = [author])]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

/// Rails `default_scope { includes(:author).references(:author).where(authors: { active: true }) }`: the
/// scope joins and filters on the author, `default_eager_load` reads the author from that join.
#[model(
    table_name = "de_posts",
    default_scope = |q| q.joins(Live::author).filter(Author::active.eq(true)),
    default_eager_load = [author]
)]
#[belongs_to(author: Author)]
pub struct Live {
    pub id: Id<Live>,
    pub author_id: Id<Author>,
    pub title: String,
}

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

fn take(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE de_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, active BOOLEAN NOT NULL)",
    "CREATE TABLE de_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS de_posts",
    "DROP TABLE IF EXISTS de_authors",
    "CREATE TABLE de_authors (id bigserial PRIMARY KEY, name text NOT NULL, active boolean NOT NULL)",
    "CREATE TABLE de_posts (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "ann")
        .set(Author::active, true)
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "bob")
        .set(Author::active, false)
        .create()
        .on(db)
        .await?;
    Author::new()
        .set(Author::name, "cy")
        .set(Author::active, true)
        .create()
        .on(db)
        .await?;
    for (author, title) in [(&ann, "one"), (&ann, "two"), (&bob, "three")] {
        Post::new()
            .set(Post::author_id, author.id)
            .set(Post::title, title)
            .create()
            .on(db)
            .await?;
    }
    let seen = capture(db);
    let pg = db.dialect() == Dialect::Postgres;
    let fit = |sql: &str| -> String {
        if !pg {
            return sql.to_owned();
        }
        let mut n = 0;
        sql.chars()
            .map(|c| {
                if c == '?' {
                    n += 1;
                    format!("${n}")
                } else {
                    c.to_string()
                }
            })
            .collect()
    };
    let last = |seen: &Arc<Mutex<Vec<String>>>| take(seen).pop().unwrap_or_default();

    // A belongs_to: one statement, the author comes with each post.
    let posts = Post::query().order(Post::id).all().on(db).await?;
    let sql = take(&seen);
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert_eq!(
        sql[0],
        r#"SELECT "de_posts"."id" AS "t0_r0", "de_posts"."author_id" AS "t0_r1", "de_posts"."title" AS "t0_r2", "de_authors"."id" AS "t1_r0", "de_authors"."name" AS "t1_r1", "de_authors"."active" AS "t1_r2" FROM "de_posts" LEFT OUTER JOIN "de_authors" ON "de_authors"."id" = "de_posts"."author_id" ORDER BY "de_posts"."id" ASC"#
    );
    let names: Vec<&str> = posts.iter().map(|p| p.author().name.as_str()).collect();
    assert_eq!(names, ["ann", "ann", "bob"]);

    // Conditions on the model's own columns, find, first and count all carry the join.
    let found = Post::query().find(posts[2].id).on(db).await?;
    assert_eq!(found.author().name, "bob");
    assert_eq!(take(&seen).len(), 1);
    let one = Post::filter(Post::title.eq("two"))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(one.author().name, "ann");
    assert_eq!(Post::query().count().on(db).await?, 3);
    let counted = last(&seen);
    assert!(counted.starts_with("SELECT COUNT(*) FROM"), "{counted}");

    // A has_many: the joined rows fold into one parent each, and a parent with none has an empty list.
    let authors = Author::query().order(Author::id).all().on(db).await?;
    let sql = last(&seen);
    assert!(
        sql.contains(r#"LEFT OUTER JOIN "de_posts" ON "de_posts"."author_id" = "de_authors"."id""#),
        "{sql}"
    );
    let shape: Vec<(String, usize)> = authors
        .iter()
        .map(|a| (a.name.clone(), a.posts().len()))
        .collect();
    assert_eq!(
        shape,
        [("ann".into(), 2), ("bob".into(), 1), ("cy".into(), 0)]
    );
    // A window over a joined has_many cuts parents, not joined rows.
    let two = Author::query()
        .order(Author::id)
        .limit(2)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        two.iter().map(|a| a.posts().len()).collect::<Vec<_>>(),
        [2, 1]
    );
    take(&seen);

    // `unscoped()` is the plain table: no join, no accessor.
    let plain = Post::unscoped().order(Post::id).all().on(db).await?;
    assert_eq!(plain.len(), 3);
    let sql = last(&seen);
    assert!(!sql.contains("JOIN"), "{sql}");

    // Preloads still compose beside it.
    let both = Post::query()
        .includes(Post::author)
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(both.len(), 3);

    // A scope that joins and filters, plus the eager load: still one statement, and the join is the
    // scope's own (INNER), not a second one.
    let live = Live::query().order(Live::id).all().on(db).await?;
    let sql = last(&seen);
    assert_eq!(
        sql,
        fit(
            r#"SELECT "de_posts"."id" AS "t0_r0", "de_posts"."author_id" AS "t0_r1", "de_posts"."title" AS "t0_r2", "de_authors"."id" AS "t1_r0", "de_authors"."name" AS "t1_r1", "de_authors"."active" AS "t1_r2" FROM "de_posts" INNER JOIN "de_authors" ON "de_authors"."id" = "de_posts"."author_id" WHERE "de_authors"."active" = ? ORDER BY "de_posts"."id" ASC"#
        )
    );
    assert_eq!(
        live.iter()
            .map(|p| p.author().name.as_str())
            .collect::<Vec<_>>(),
        ["ann", "ann"]
    );

    // Writes through the query: the join is rewritten out of the statement, not sent to `DELETE`.
    take(&seen);
    assert_eq!(
        Post::filter(Post::title.eq("three"))
            .delete_all()
            .on(db)
            .await?,
        1
    );
    let sql = last(&seen);
    assert!(sql.starts_with(r#"DELETE FROM "de_posts" WHERE"#), "{sql}");
    assert_eq!(Post::query().count().on(db).await?, 2);

    // `to_sql` shows the join per dialect.
    let sql = Post::query().to_sql(db.dialect())?;
    assert!(sql.contains(r#"LEFT OUTER JOIN "de_authors""#), "{sql}");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_default_eager: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE de_posts", "DROP TABLE de_authors"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
