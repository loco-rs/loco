//! Newcomer trial XJ (D1842). A soft `delete` is an `UPDATE`, so the record's
//! `has_and_belongs_to_many` join rows stay and `restore` gives its labels back; only
//! `force_destroy` (and the delete of a model that is not soft) takes the join rows
//! (Rails: a soft delete written as `update` never runs the habtm `destroy` callback).
//! Runs on SQLite always and on Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §115 is `guide_soft_delete_keeps_join_rows`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xj_issues")]
#[has_and_belongs_to_many(labels: Label, join_table = "xj_issues_labels")]
pub struct Issue {
    pub id: Id<Issue>,
    pub title: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

#[model(table_name = "xj_labels")]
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
    Ok(
        raw::query::<(i64,)>("SELECT COUNT(*) FROM xj_issues_labels")
            .all()
            .on(db)
            .await?[0]
            .0,
    )
}

/// Delete keeps the join rows, restore returns the labels, force delete takes them.
async fn guide_soft_delete_keeps_join_rows(db: &Db) -> Result<()> {
    let bug = Label::new().set(Label::name, "bug").create().on(db).await?;
    let docs = Label::new()
        .set(Label::name, "docs")
        .create()
        .on(db)
        .await?;
    let issue = Issue::new()
        .set(Issue::title, "Crash")
        .create()
        .on(db)
        .await?;
    issue.assoc(Issue::labels).push(&bug).on(db).await?;
    issue.assoc(Issue::labels).push(&docs).on(db).await?;
    assert_eq!(join_rows(db).await?, 2);

    issue.clone().destroy().on(db).await?;
    // marked, hidden, and its join rows are still there
    assert!(Issue::find(issue.id).on(db).await.is_err());
    assert_eq!(join_rows(db).await?, 2);
    // a join over the soft model leaves the marked row out
    assert_eq!(Label::query().joins(Label::issues).count().on(db).await?, 0);

    let back = Issue::query()
        .only_deleted()
        .sole()
        .on(db)
        .await?
        .restore()
        .on(db)
        .await?;
    let mut names: Vec<String> = back
        .related(Issue::labels)
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|l| l.name)
        .collect();
    names.sort();
    assert_eq!(names, ["bug", "docs"]);

    back.force_destroy().on(db).await?;
    assert_eq!(join_rows(db).await?, 0);
    Ok(())
}

#[model(table_name = "xj_stickers")]
pub struct Sticker {
    pub id: Id<Sticker>,
    #[polymorphic(Issue, Label)]
    pub subject: StickerSubject,
}

/// A polymorphic target that is gone: strict preload is `NotFound`, `.optional()` answers nil
/// (Rails' default `preload(:subject)`), and the other rows still load.
async fn guide_morph_optional(db: &Db) -> Result<()> {
    let bug = Label::new()
        .set(Label::name, "keep")
        .create()
        .on(db)
        .await?;
    let gone = Issue::new()
        .set(Issue::title, "gone")
        .create()
        .on(db)
        .await?;
    Sticker::new()
        .set(Sticker::subject, bug.id)
        .create()
        .on(db)
        .await?;
    Sticker::new()
        .set(Sticker::subject, gone.id)
        .create()
        .on(db)
        .await?;
    gone.force_destroy().on(db).await?;
    let strict = Sticker::query()
        .includes(Sticker::subject)
        .all()
        .on(db)
        .await;
    assert!(matches!(strict, Err(Error::NotFound { .. })));
    let rows = Sticker::query()
        .includes(Sticker::subject.optional())
        .order(Sticker::id)
        .all()
        .on(db)
        .await?;
    assert!(rows[0].subject().is_some());
    assert!(rows[1].subject().is_none());
    Ok(())
}

#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn anon(n: Option<String>) -> Option<String> {
    let t = n.unwrap_or_default().trim().to_owned();
    Some(if t.is_empty() { "anon".to_owned() } else { t })
}

#[model(table_name = "xj_profiles")]
pub struct Profile {
    pub id: Id<Profile>,
    #[column(normalize = anon, apply_to_nil)]
    pub nick: Option<String>,
}

/// Rails `normalizes :nick, with: .., apply_to_nil: true`: an explicit nil goes through the normalizer,
/// an unset attribute stays NULL, and a finder's value is normalized too.
async fn guide_apply_to_nil(db: &Db) -> Result<()> {
    let unset = Profile::new().create().on(db).await?;
    assert_eq!(unset.nick, None);
    let nil = Profile::new()
        .set(Profile::nick, None::<String>)
        .create()
        .on(db)
        .await?;
    assert_eq!(nil.nick.as_deref(), Some("anon"));
    let spaced = Profile::new()
        .set(Profile::nick, "  x ")
        .create()
        .on(db)
        .await?;
    assert_eq!(spaced.nick.as_deref(), Some("x"));
    assert_eq!(
        Profile::normalize_nick(None::<String>).as_deref(),
        Some("anon")
    );
    let found = Profile::filter(Profile::nick.eq("  ")).ids().on(db).await?;
    assert_eq!(found, vec![nil.id]);
    Ok(())
}

#[model(
    table_name = "xj_pages",
    alias_attribute(heading = "title", reads = "hits")
)]
pub struct Page {
    pub id: Id<Page>,
    pub title: String,
    #[column(default)]
    pub hits: i32,
}

/// `alias_attribute :heading, :title`: the alias is a second const of the column and a second setter
/// on the create shape and the changeset; the SQL names the real column.
async fn guide_alias_attribute(db: &Db) -> Result<()> {
    let page = Page::new()
        .set(Page::title, "Hi")
        .set(Page::hits, 2)
        .create()
        .on(db)
        .await?;
    let page = page
        .change()
        .set(Page::title, "Bye")
        .set(Page::hits, Page::reads + 1)
        .update()
        .on(db)
        .await?;
    assert_eq!((page.title.as_str(), page.hits), ("Bye", 3));
    let sql = Page::filter(Page::heading.eq("Bye"))
        .order(Page::reads)
        .to_sql(db.dialect())?;
    assert!(
        sql.contains("\"xj_pages\".\"title\" = ") && sql.contains("ORDER BY \"xj_pages\".\"hits\""),
        "{sql}"
    );
    assert_eq!(
        Page::filter(Page::heading.eq("Bye")).count().on(db).await?,
        1
    );
    Ok(())
}

#[model(table_name = "xj_locked", timestamps)]
pub struct Locked {
    pub id: Id<Locked>,
    pub n: i32,
    #[lock_version]
    pub v: i32,
}

/// Rails' `StaleObjectError#attempted_action`: `update`, `destroy` or `touch`.
async fn guide_stale_action(db: &Db) -> Result<()> {
    let one = Locked::new().set(Locked::n, 1).create().on(db).await?;
    let two = Locked::find(one.id).on(db).await?;
    one.change().set(Locked::n, 2).update().on(db).await?;
    let Err(Error::Stale { action, model, .. }) =
        two.change().set(Locked::n, 3).update().on(db).await
    else {
        panic!("update")
    };
    assert_eq!((action, model), ("update", "Locked"));
    let Err(Error::Stale { action, .. }) = two.touch().on(db).await else {
        panic!("touch")
    };
    assert_eq!(action, "touch");
    let Err(Error::Stale { action, .. }) = two.destroy().on(db).await else {
        panic!("destroy")
    };
    assert_eq!(action, "destroy");
    Ok(())
}

/// PostgreSQL: `advisory_lock` tries, `advisory_lock_wait` blocks until the other session lets go.
async fn guide_advisory_wait(db: &Db) -> Result<()> {
    let a = db.acquire().await?;
    let b = db.acquire().await?;
    assert!(a.advisory_lock(7_007).await?);
    assert!(!b.advisory_lock(7_007).await?);
    let order = std::sync::Mutex::new(Vec::new());
    tokio::join!(
        async {
            b.advisory_lock_wait(7_007).await.unwrap();
            order.lock().unwrap().push("b");
        },
        async {
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
            order.lock().unwrap().push("a");
            a.release_advisory_lock(7_007).await.unwrap();
        }
    );
    assert_eq!(order.into_inner().unwrap(), ["a", "b"]);
    assert!(b.release_advisory_lock(7_007).await?);
    Ok(())
}

#[model(table_name = "xj_owners")]
#[has_many(things: Thing)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "xj_things")]
#[belongs_to(owner: Owner)]
pub struct Thing {
    pub id: Id<Thing>,
}

/// Rails `action_on_strict_loading_violation = :log`: the lazy read runs and is reported.
async fn guide_strict_log(db: &Db) -> Result<()> {
    let owner = Owner::new().create().on(db).await?;
    Thing::new()
        .set(Thing::owner_id, owner.id)
        .create()
        .on(db)
        .await?;
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_strict_loading_violation(move |e| {
        sink.lock()
            .unwrap()
            .push((e.owner().to_owned(), e.association().to_owned()));
    });
    let owners = Owner::query().strict_loading().all().on(db).await?;
    assert!(matches!(
        owners[0].related(Owner::things).all().on(db).await,
        Err(Error::StrictLoading { .. })
    ));
    db.set_action_on_strict_loading_violation(loco_orm::StrictLoadingAction::Log);
    assert_eq!(
        owners[0].related(Owner::things).all().on(db).await?.len(),
        1
    );
    db.set_action_on_strict_loading_violation(loco_orm::StrictLoadingAction::Raise);
    assert!(owners[0].related(Owner::things).all().on(db).await.is_err());
    assert_eq!(
        *seen.lock().unwrap(),
        vec![("Owner".to_owned(), "things".to_owned())]
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    raw::execute("CREATE TABLE xj_stickers (id INTEGER PRIMARY KEY AUTOINCREMENT, subject_type TEXT NOT NULL, subject_id INTEGER NOT NULL)")
        .run().on(&db)
        .await?;
    raw::execute("CREATE TABLE xj_profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, nick TEXT)")
        .run()
        .on(&db)
        .await?;
    guide_soft_delete_keeps_join_rows(&db).await?;
    guide_morph_optional(&db).await?;
    raw::execute("CREATE TABLE xj_pages (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, hits INTEGER NOT NULL DEFAULT 0)").run().on(&db).await?;
    guide_apply_to_nil(&db).await?;
    guide_alias_attribute(&db).await?;
    raw::execute("CREATE TABLE xj_locked (id INTEGER PRIMARY KEY AUTOINCREMENT, n INTEGER NOT NULL, v INTEGER NOT NULL DEFAULT 0, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)").run().on(&db).await?;
    guide_stale_action(&db).await?;
    raw::execute("CREATE TABLE xj_owners (id INTEGER PRIMARY KEY AUTOINCREMENT)")
        .run()
        .on(&db)
        .await?;
    raw::execute(
        "CREATE TABLE xj_things (id INTEGER PRIMARY KEY AUTOINCREMENT, owner_id INTEGER NOT NULL)",
    )
    .run()
    .on(&db)
    .await?;
    guide_strict_log(&db).await?;
    let conn = db.acquire().await?;
    assert!(matches!(
        conn.advisory_lock_wait(1).await,
        Err(Error::Unsupported { .. })
    ));
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xj_trial: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    raw::execute("DROP TABLE IF EXISTS xj_stickers")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xj_stickers (id bigserial PRIMARY KEY, subject_type text NOT NULL, subject_id bigint NOT NULL)")
        .run().on(&db)
        .await?;
    guide_soft_delete_keeps_join_rows(&db).await?;
    raw::execute("DROP TABLE IF EXISTS xj_profiles")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xj_profiles (id bigserial PRIMARY KEY, nick text)")
        .run()
        .on(&db)
        .await?;
    guide_morph_optional(&db).await?;
    guide_apply_to_nil(&db).await?;
    raw::execute("DROP TABLE IF EXISTS xj_pages")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xj_pages (id bigserial PRIMARY KEY, title text NOT NULL, hits integer NOT NULL DEFAULT 0)").run().on(&db).await?;
    guide_alias_attribute(&db).await?;
    raw::execute("DROP TABLE IF EXISTS xj_locked")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xj_locked (id bigserial PRIMARY KEY, n integer NOT NULL, v integer NOT NULL DEFAULT 0, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)").run().on(&db).await?;
    guide_stale_action(&db).await?;
    guide_advisory_wait(&db).await?;
    raw::execute("DROP TABLE IF EXISTS xj_things")
        .run()
        .on(&db)
        .await?;
    raw::execute("DROP TABLE IF EXISTS xj_owners")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xj_owners (id bigserial PRIMARY KEY)")
        .run()
        .on(&db)
        .await?;
    raw::execute("CREATE TABLE xj_things (id bigserial PRIMARY KEY, owner_id bigint NOT NULL)")
        .run()
        .on(&db)
        .await?;
    guide_strict_log(&db).await?;
    for statement in [
        "DROP TABLE xj_things",
        "DROP TABLE xj_owners",
        "DROP TABLE xj_locked",
        "DROP TABLE xj_pages",
        "DROP TABLE xj_profiles",
        "DROP TABLE xj_stickers",
        "DROP TABLE xj_issues_labels",
        "DROP TABLE xj_issues",
        "DROP TABLE xj_labels",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
