//! Unit MS (D247): `select_partial` (`Partial<M>`), `from_cte` and the CTEs of a `merge`.
//! SQL snapshots for SQLite and Postgres; the behaviour runs against SQLite always and
//! Postgres when `ORM_PG_URL` is set. `docs/guide/querying.md` §135 is `guide_partial_records`
//! and `guide_cte_as_table`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::type_complexity
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::sql::sum;
use loco_orm::Dialect;

#[model(table_name = "ms_posts")]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub tags_count: i32,
    pub note: Option<String>,
}

#[model(table_name = "ms_comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}

/// The common table `ms_tagged`: the posts with a tag.
#[model(table_name = "ms_tagged")]
pub struct Tagged {
    #[primary_key]
    pub id: Id<Post>,
    pub title: String,
    pub tags_count: i32,
}

/// The common table `ms_popular`: the posts with a tag, again, under another name.
#[model(table_name = "ms_popular")]
pub struct Popular {
    #[primary_key]
    pub id: Id<Post>,
    pub title: String,
    pub tags_count: i32,
}

/// The derived table `ms_tally`: comments per post, under names `ms_comments` does not have.
#[model(table_name = "ms_tally")]
pub struct Tally {
    #[primary_key]
    pub n: i64,
    pub post: Id<Post>,
}

fn tally() -> Query<Tally, Tally, ()> {
    Query::<Tally>::derived(Comment::query().group(Comment::post_id).select((
        loco_orm::sql::count().as_(Tally::n),
        Comment::post_id.as_(Tally::post),
    )))
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE ms_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, \
     tags_count INTEGER NOT NULL, note TEXT)",
    "CREATE TABLE ms_comments (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     post_id INTEGER NOT NULL REFERENCES ms_posts(id), body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS ms_comments",
    "DROP TABLE IF EXISTS ms_posts",
    "CREATE TABLE ms_posts (id bigserial PRIMARY KEY, title text NOT NULL, \
     tags_count integer NOT NULL, note text)",
    "CREATE TABLE ms_comments (id bigserial PRIMARY KEY, \
     post_id bigint NOT NULL REFERENCES ms_posts(id), body text NOT NULL)",
];

fn tagged() -> Query<Tagged, Tagged, ()> {
    Query::<Tagged>::cte(Post::filter(Post::tags_count.gt(0)).select((
        Post::id,
        Post::title,
        Post::tags_count,
    )))
}

fn popular() -> Query<Popular, Popular, ()> {
    Query::<Popular>::cte(Post::filter(Post::tags_count.gt(1)).select((
        Post::id,
        Post::title,
        Post::tags_count,
    )))
}

#[track_caller]
fn snap<F>(name: &str, build: F, sqlite: &str, postgres: &str)
where
    F: Fn(Dialect) -> Result<String>,
{
    let [s, p] = [Dialect::Sqlite, Dialect::Postgres].map(|d| match build(d) {
        Ok(text) => text,
        Err(other) => format!("error: {other}"),
    });
    assert!(
        s == sqlite && p == postgres,
        "{name}\n  sqlite:   {s}\n  postgres: {p}"
    );
}

#[test]
fn select_partial_statement_is_a_plain_select() {
    snap(
        "select_partial",
        |d| {
            Comment::query()
                .select_partial((Comment::id, Comment::body))
                .to_sql(d)
        },
        r#"SELECT "ms_comments"."id", "ms_comments"."body" FROM "ms_comments""#,
        r#"SELECT "ms_comments"."id", "ms_comments"."body" FROM "ms_comments""#,
    );
}

#[test]
fn from_cte_reads_the_common_table_under_the_models_name() {
    snap(
        "from_cte",
        |d| {
            Post::filter(Post::title.ne("x"))
                .from_cte(&tagged())
                .select(Post::id)
                .to_sql(d)
        },
        r#"WITH "ms_tagged" AS (SELECT "ms_posts"."id", "ms_posts"."title", "ms_posts"."tags_count" FROM "ms_posts" WHERE "ms_posts"."tags_count" > ?) SELECT "ms_posts"."id" FROM "ms_tagged" AS "ms_posts" WHERE "ms_posts"."title" <> ?"#,
        r#"WITH "ms_tagged" AS (SELECT "ms_posts"."id", "ms_posts"."title", "ms_posts"."tags_count" FROM "ms_posts" WHERE "ms_posts"."tags_count" > $1) SELECT "ms_posts"."id" FROM "ms_tagged" "ms_posts" WHERE "ms_posts"."title" <> $2"#,
    );
}

#[test]
fn merge_keeps_two_definitions_of_one_name() {
    let one = Post::query().from_cte(&tagged());
    let again = Post::query().from_cte(&tagged());
    snap(
        "same definition once",
        |d| one.clone().merge(again.clone()).select(Post::id).to_sql(d),
        r#"WITH "ms_tagged" AS (SELECT "ms_posts"."id", "ms_posts"."title", "ms_posts"."tags_count" FROM "ms_posts" WHERE "ms_posts"."tags_count" > ?) SELECT "ms_posts"."id" FROM "ms_tagged" AS "ms_posts""#,
        r#"WITH "ms_tagged" AS (SELECT "ms_posts"."id", "ms_posts"."title", "ms_posts"."tags_count" FROM "ms_posts" WHERE "ms_posts"."tags_count" > $1) SELECT "ms_posts"."id" FROM "ms_tagged" "ms_posts""#,
    );
}

#[test]
fn eight_order_terms_and_sixteen_projection_entries_compile() {
    snap(
        "order 8",
        |d| {
            Post::query()
                .order((
                    Post::id.asc(),
                    Post::title.asc(),
                    Post::tags_count.asc(),
                    Post::note.asc(),
                    Post::id.desc(),
                    Post::title.desc(),
                    Post::tags_count.desc(),
                    Post::note.desc(),
                ))
                .select(Post::id)
                .to_sql(d)
        },
        r#"SELECT "ms_posts"."id" FROM "ms_posts" ORDER BY "ms_posts"."id" ASC, "ms_posts"."title" ASC, "ms_posts"."tags_count" ASC, "ms_posts"."note" ASC, "ms_posts"."id" DESC, "ms_posts"."title" DESC, "ms_posts"."tags_count" DESC, "ms_posts"."note" DESC"#,
        r#"SELECT "ms_posts"."id" FROM "ms_posts" ORDER BY "ms_posts"."id" ASC, "ms_posts"."title" ASC, "ms_posts"."tags_count" ASC, "ms_posts"."note" ASC, "ms_posts"."id" DESC, "ms_posts"."title" DESC, "ms_posts"."tags_count" DESC, "ms_posts"."note" DESC"#,
    );
}

#[test]
fn derived_reads_a_select_as_a_table_of_its_own() {
    snap(
        "derived",
        |d| tally().order(Tally::n.desc()).select(Tally::n).to_sql(d),
        r#"SELECT "ms_tally"."n" FROM (SELECT COUNT(*) AS "n", "ms_comments"."post_id" AS "post" FROM "ms_comments" GROUP BY "ms_comments"."post_id") AS "ms_tally" ORDER BY "ms_tally"."n" DESC"#,
        r#"SELECT "ms_tally"."n" FROM (SELECT COUNT(*) AS "n", "ms_comments"."post_id" AS "post" FROM "ms_comments" GROUP BY "ms_comments"."post_id") AS "ms_tally" ORDER BY "ms_tally"."n" DESC"#,
    );
}

/// The comments per post as a select (the derived table `ms_tally` of a join).
fn counts_select() -> loco_orm::Select<impl Sized, (i64, Id<Post>)> {
    Comment::query().group(Comment::post_id).select((
        loco_orm::sql::count().as_(Tally::n),
        Comment::post_id.as_(Tally::post),
    ))
}

#[test]
fn join_derived_joins_a_select_under_the_shape_models_name() {
    let inner = r#"(SELECT COUNT(*) AS "n", "ms_comments"."post_id" AS "post" FROM "ms_comments" GROUP BY "ms_comments"."post_id") AS "ms_tally""#;
    let inner_sqlite = format!(
        r#"SELECT "ms_posts"."title" FROM "ms_posts" INNER JOIN {inner} ON "ms_tally"."post" = "ms_posts"."id" ORDER BY "ms_posts"."id" ASC"#
    );
    snap(
        "join_derived",
        |d| {
            Post::query()
                .join_derived::<Tally, _, _, _>(counts_select(), Tally::post.eq(Post::id))
                .order(Post::id.asc())
                .select(Post::title)
                .to_sql(d)
        },
        &inner_sqlite,
        &inner_sqlite,
    );
    let left = format!(
        r#"SELECT "ms_posts"."title" FROM "ms_posts" LEFT OUTER JOIN {inner} ON "ms_tally"."post" = "ms_posts"."id" ORDER BY "ms_posts"."id" ASC"#
    );
    snap(
        "left_join_derived",
        |d| {
            Post::query()
                .left_join_derived::<Tally, _, _, _>(counts_select(), Tally::post.eq(Post::id))
                .order(Post::id.asc())
                .select(Post::title)
                .to_sql(d)
        },
        &left,
        &left,
    );
}

async fn seed(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let one = Post::new()
        .set(Post::title, "one")
        .set(Post::tags_count, 0)
        .create()
        .on(db)
        .await?;
    let two = Post::new()
        .set(Post::title, "two")
        .set(Post::tags_count, 2)
        .set(Post::note, "n")
        .create()
        .on(db)
        .await?;
    let three = Post::new()
        .set(Post::title, "three")
        .set(Post::tags_count, 1)
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, one.id)
        .set(Comment::body, "first")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, one.id)
        .set(Comment::body, "second")
        .create()
        .on(db)
        .await?;
    Comment::new()
        .set(Comment::post_id, two.id)
        .set(Comment::body, "third")
        .create()
        .on(db)
        .await?;
    let _ = three;
    Ok(())
}

/// Rails `post.comments.select(:id, :body).first.attributes.keys`.
async fn guide_partial_records(db: &Db) -> Result<()> {
    let one = Post::query()
        .order(Post::id.asc())
        .first()
        .on(db)
        .await?
        .unwrap();
    let rows = one
        .related(Post::comments)
        .order(Comment::id.asc())
        .select_partial((Comment::id, Comment::body))
        .all()
        .on(db)
        .await?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].attribute_names(), vec!["id", "body"]);
    assert!(rows[0].has(Comment::body));
    assert!(!rows[0].has(Comment::post_id));
    assert_eq!(rows[0].get(Comment::body)?, "first");
    // Rails raises `MissingAttributeError`; here the error names the model and the column.
    assert!(matches!(
        rows[0].get(Comment::post_id),
        Err(Error::MissingAttribute {
            model: "Comment",
            column: "post_id"
        })
    ));
    Ok(())
}

/// Rails `Post.with(tagged: ..).from("tagged AS posts")`.
async fn guide_cte_as_table(db: &Db) -> Result<()> {
    let ids = Post::query()
        .from_cte(&tagged())
        .order(Post::id.asc())
        .select(Post::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(ids.len(), 2);
    let both = Post::filter(Post::tags_count.gt(1))
        .merge(Post::query().from_cte(&tagged()))
        .select(Post::title)
        .all()
        .on(db)
        .await?;
    assert_eq!(both, vec!["two".to_owned()]);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    seed(db, ddl).await?;
    guide_partial_records(db).await?;
    // A nullable column reads as an `Option`; a NULL cell is `None`, a set one `Some`.
    let posts = Post::query()
        .order(Post::id.asc())
        .select_partial((Post::title, Post::note))
        .all()
        .on(db)
        .await?;
    assert_eq!(posts[0].get(Post::note)?, None);
    assert_eq!(posts[1].get(Post::note)?, Some("n".to_owned()));
    // Rails: title, note and the key as nil (D1915).
    assert_eq!(posts[1].len(), 3);
    guide_cte_as_table(db).await?;
    // A projection of 16 entries (SPEC §4.6) reads and decodes every one.
    let wide = Post::query()
        .order(Post::id.asc())
        .select((
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::id,
            Post::tags_count,
        ))
        .all()
        .on(db)
        .await?;
    assert_eq!(wide.len(), 3);
    assert_eq!(wide[0].0, wide[0].14);
    assert_eq!(wide[1].15, 2);
    // A loaded relation answers `pluck` / `pick` from its rows, and sends nothing.
    let loaded = Post::query()
        .order(Post::id.asc())
        .limit(2)
        .load()
        .on(db)
        .await?;
    assert_eq!(
        loaded.pluck(Post::title)?,
        vec!["one".to_owned(), "two".to_owned()]
    );
    assert_eq!(loaded.pluck(Post::note)?, vec![None, Some("n".to_owned())]);
    assert_eq!(loaded.pick(Post::tags_count)?, Some(0));
    // `Comment.from(counts)` reading columns only the derived table has.
    let top = tally()
        .order(Tally::n.desc())
        .select(Tally::n)
        .all()
        .on(db)
        .await?;
    assert_eq!(top, vec![2, 1]);
    let total = tally().select(sum(Tally::n)).one().on(db).await?;
    assert_eq!(total, Some(3));
    // A select joined as a derived table: only the posts with comments, and their counts.
    let counted = Post::query()
        .join_derived::<Tally, _, _, _>(counts_select(), Tally::post.eq(Post::id))
        .order(Post::id.asc())
        .select((Post::title, Tally::n))
        .all()
        .on(db)
        .await?;
    assert_eq!(counted, vec![("one".to_owned(), 2), ("two".to_owned(), 1)]);
    // A left join keeps the post without comments; its derived columns read as `None`.
    let all = Post::query()
        .left_join_derived::<Tally, _, _, _>(counts_select(), Tally::post.eq(Post::id))
        .order(Post::id.asc())
        .select((Post::title, Tally::n))
        .all()
        .on(db)
        .await?;
    assert_eq!(
        all,
        vec![
            ("one".to_owned(), Some(2)),
            ("two".to_owned(), Some(1)),
            ("three".to_owned(), None),
        ]
    );
    // Two CTEs of one name with different definitions reach the database, which refuses them.
    let clash = Query::<Popular>::cte(Post::filter(Post::tags_count.gt(5)).select((
        Post::id,
        Post::title,
        Post::tags_count,
    )));
    let refused = Post::query()
        .from_cte(&popular())
        .merge(Post::query().from_cte(&clash))
        .select(Post::id)
        .all()
        .on(db)
        .await;
    assert!(refused.is_err());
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
        eprintln!("ms_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in ["DROP TABLE ms_comments", "DROP TABLE ms_posts"] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
