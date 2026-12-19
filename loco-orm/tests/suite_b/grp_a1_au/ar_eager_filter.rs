//! Unit AR (D1348): a typed filter on the eager-joined table after `query()`. A model with
//! `default_eager_load = [author]` has `Model::query()` over the scope that includes the joined
//! `Author`, so `Post::query().filter(Author::active.eq(true))` type-checks (no `.joins(..)`
//! needed) and sends the statement's one `LEFT JOIN` with the `WHERE`. SQLite and (with
//! `ORM_PG_URL`) Postgres. `docs/guide/querying.md` §356 is `guide_default_eager`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "ef_authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub active: bool,
}

#[model(table_name = "ef_topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub label: String,
}

#[model(table_name = "ef_posts", default_eager_load = [author])]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
}

/// Two eager relations: both tables are in the scope of `query()`.
#[model(table_name = "ef_notes", default_eager_load = [author, topic])]
#[belongs_to(author: Author)]
#[belongs_to(topic: Topic)]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: Id<Author>,
    pub topic_id: Id<Topic>,
    pub body: String,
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

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE ef_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, active BOOLEAN NOT NULL)",
    "CREATE TABLE ef_topics (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL)",
    "CREATE TABLE ef_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
    "CREATE TABLE ef_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, topic_id INTEGER NOT NULL, body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS ef_notes",
    "DROP TABLE IF EXISTS ef_posts",
    "DROP TABLE IF EXISTS ef_topics",
    "DROP TABLE IF EXISTS ef_authors",
    "CREATE TABLE ef_authors (id bigserial PRIMARY KEY, name text NOT NULL, active boolean NOT NULL)",
    "CREATE TABLE ef_topics (id bigserial PRIMARY KEY, label text NOT NULL)",
    "CREATE TABLE ef_posts (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
    "CREATE TABLE ef_notes (id bigserial PRIMARY KEY, author_id bigint NOT NULL, topic_id bigint NOT NULL, body text NOT NULL)",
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
    for (author, title) in [(&ann, "one"), (&ann, "two"), (&bob, "three")] {
        Post::new()
            .set(Post::author_id, author.id)
            .set(Post::title, title)
            .create()
            .on(db)
            .await?;
    }
    let rust = Topic::new()
        .set(Topic::label, "rust")
        .create()
        .on(db)
        .await?;
    let sql = Topic::new()
        .set(Topic::label, "sql")
        .create()
        .on(db)
        .await?;
    for (author, topic, body) in [(&ann, &rust, "a"), (&ann, &sql, "b"), (&bob, &rust, "c")] {
        Note::new()
            .set(Note::author_id, author.id)
            .set(Note::topic_id, topic.id)
            .set(Note::body, body)
            .create()
            .on(db)
            .await?;
    }
    let seen = capture(db);
    let pg = db.dialect() == loco_orm::Dialect::Postgres;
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

    // The filter on the eager table follows `query()` directly: one statement, one LEFT JOIN.
    let live = Post::query()
        .filter(Author::active.eq(true))
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    let sql = take(&seen);
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert_eq!(
        sql[0],
        fit(
            r#"SELECT "ef_posts"."id" AS "t0_r0", "ef_posts"."author_id" AS "t0_r1", "ef_posts"."title" AS "t0_r2", "ef_authors"."id" AS "t1_r0", "ef_authors"."name" AS "t1_r1", "ef_authors"."active" AS "t1_r2" FROM "ef_posts" LEFT OUTER JOIN "ef_authors" ON "ef_authors"."id" = "ef_posts"."author_id" WHERE "ef_authors"."active" = ? ORDER BY "ef_posts"."id" ASC"#
        )
    );
    assert_eq!(
        live.iter()
            .map(|p| (p.title.as_str(), p.author().name.as_str()))
            .collect::<Vec<_>>(),
        [("one", "ann"), ("two", "ann")]
    );

    // `Model::filter` takes it too, and it mixes with the model's own columns.
    let both = Post::filter(Author::name.eq("ann"))
        .filter(Post::title.eq("two"))
        .all()
        .on(db)
        .await?;
    assert_eq!(both.len(), 1);
    assert_eq!(both[0].author().name, "ann");
    take(&seen);

    // Ordering, counting and aggregates over the joined column.
    let by_author = Post::query()
        .order(Author::name.desc())
        .order(Post::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(by_author[0].title, "three");
    assert_eq!(
        Post::query()
            .filter(Author::active.eq(false))
            .count()
            .on(db)
            .await?,
        1
    );
    take(&seen);

    // Two eager relations: both tables are in scope.
    let notes = Note::query()
        .filter(Author::active.eq(true))
        .filter(Topic::label.eq("sql"))
        .all()
        .on(db)
        .await?;
    let sql = take(&seen);
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert_eq!(sql[0].matches("LEFT OUTER JOIN").count(), 2, "{}", sql[0]);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].body, "b");
    assert_eq!(notes[0].topic().label, "sql");

    // The explicit `.joins(..)` form still works: it grows the scope as before and reuses the
    // eager join (one INNER JOIN, not two).
    let joined = Post::query()
        .joins(Post::author)
        .filter(Author::active.eq(true))
        .all()
        .on(db)
        .await?;
    let sql = take(&seen);
    assert_eq!(joined.len(), 2);
    assert_eq!(sql[0].matches("JOIN").count(), 1, "{}", sql[0]);
    assert!(sql[0].contains("INNER JOIN"), "{}", sql[0]);
    let model_join = Post::joins(Post::author)
        .filter(Author::active.eq(false))
        .all()
        .on(db)
        .await?;
    assert_eq!(model_join.len(), 1);
    take(&seen);

    // `unscoped()` has no join, so the table is not in its scope (a filter on it does not compile).
    let plain = Post::unscoped()
        .filter(Post::title.eq("one"))
        .all()
        .on(db)
        .await?;
    assert_eq!(plain.len(), 1);
    assert!(!take(&seen)[0].contains("JOIN"));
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
        eprintln!("ar_eager_filter: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for table in ["ef_notes", "ef_posts", "ef_topics", "ef_authors"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
