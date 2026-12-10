//! Newcomer trial XJ (D1842). A soft `delete` is an `UPDATE`, so the record's
//! `has_and_belongs_to_many` join rows stay and `restore` gives its labels back; only
//! `force_delete` (and the delete of a model that is not soft) takes the join rows
//! (Rails: a soft delete written as `update` never runs the habtm `destroy` callback).
//! Runs on SQLite always and on Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §115 is `guide_soft_delete_keeps_join_rows`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "xj_issues")]
#[has_and_belongs_to_many(labels: Label, join_table = "xj_issues_labels")]
pub struct Issue {
    pub id: Id<Issue>,
    pub title: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table = "xj_labels")]
#[has_and_belongs_to_many(issues: Issue, join_table = "xj_issues_labels")]
pub struct Label {
    pub id: Id<Label>,
    pub name: String,
}

const SQLITE_DDL: [&str; 3] = [
    "CREATE TABLE xj_issues (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, deleted_at TEXT)",
    "CREATE TABLE xj_labels (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE xj_issues_labels (issue_id INTEGER NOT NULL, label_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 6] = [
    "DROP TABLE IF EXISTS xj_issues_labels",
    "DROP TABLE IF EXISTS xj_issues",
    "DROP TABLE IF EXISTS xj_labels",
    "CREATE TABLE xj_issues (id bigserial PRIMARY KEY, title text NOT NULL, deleted_at timestamptz)",
    "CREATE TABLE xj_labels (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE xj_issues_labels (issue_id bigint NOT NULL, label_id bigint NOT NULL)",
];

async fn join_rows(db: &Db) -> Result<i64> {
    Ok(raw::query::<(i64,)>("SELECT COUNT(*) FROM xj_issues_labels")
        .all(db)
        .await?[0]
        .0)
}

/// Delete keeps the join rows, restore returns the labels, force delete takes them.
async fn guide_soft_delete_keeps_join_rows(db: &Db) -> Result<()> {
    let bug = Label::new().name("bug").create(db).await?;
    let docs = Label::new().name("docs").create(db).await?;
    let issue = Issue::new().title("Crash").create(db).await?;
    issue.assoc(Issue::labels).push(&bug, db).await?;
    issue.assoc(Issue::labels).push(&docs, db).await?;
    assert_eq!(join_rows(db).await?, 2);

    issue.clone().delete(db).await?;
    // marked, hidden, and its join rows are still there
    assert!(Issue::find(issue.id, db).await.is_err());
    assert_eq!(join_rows(db).await?, 2);
    // a join over the soft model leaves the marked row out
    assert_eq!(Label::query().join(Label::issues).count(db).await?, 0);

    let back = Issue::query()
        .only_deleted()
        .one(db)
        .await?
        .restore(db)
        .await?;
    let mut names: Vec<String> = back
        .related(Issue::labels)
        .all(db)
        .await?
        .into_iter()
        .map(|l| l.name)
        .collect();
    names.sort();
    assert_eq!(names, ["bug", "docs"]);

    back.force_delete(db).await?;
    assert_eq!(join_rows(db).await?, 0);
    Ok(())
}

#[model(table = "xj_stickers")]
pub struct Sticker {
    pub id: Id<Sticker>,
    #[morph_to(Issue, Label)]
    pub subject: StickerSubject,
}

/// A polymorphic target that is gone: strict preload is `NotFound`, `.optional()` answers nil
/// (Rails' default `preload(:subject)`), and the other rows still load.
async fn guide_morph_optional(db: &Db) -> Result<()> {
    let bug = Label::new().name("keep").create(db).await?;
    let gone = Issue::new().title("gone").create(db).await?;
    Sticker::new().subject(bug.id).create(db).await?;
    Sticker::new().subject(gone.id).create(db).await?;
    gone.force_delete(db).await?;
    let strict = Sticker::query().with(Sticker::subject).all(db).await;
    assert!(matches!(strict, Err(Error::NotFound { .. })));
    let rows = Sticker::query()
        .with(Sticker::subject.optional())
        .order_by(Sticker::id)
        .all(db)
        .await?;
    assert!(rows[0].subject().is_some());
    assert!(rows[1].subject().is_none());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run(&db).await?;
    }
    raw::execute("CREATE TABLE xj_stickers (id INTEGER PRIMARY KEY AUTOINCREMENT, subject_type TEXT NOT NULL, subject_id INTEGER NOT NULL)")
        .run(&db)
        .await?;
    guide_soft_delete_keeps_join_rows(&db).await?;
    guide_morph_optional(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("xj_trial: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run(&db).await?;
    }
    raw::execute("DROP TABLE IF EXISTS xj_stickers").run(&db).await?;
    raw::execute("CREATE TABLE xj_stickers (id bigserial PRIMARY KEY, subject_type text NOT NULL, subject_id bigint NOT NULL)")
        .run(&db)
        .await?;
    guide_soft_delete_keeps_join_rows(&db).await?;
    guide_morph_optional(&db).await?;
    for statement in ["DROP TABLE xj_stickers", "DROP TABLE xj_issues_labels", "DROP TABLE xj_issues", "DROP TABLE xj_labels"] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
