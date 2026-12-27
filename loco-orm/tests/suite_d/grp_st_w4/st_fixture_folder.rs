//! `FixtureFolder`: a folder of fixture files loaded with no model wiring, keys read from
//! the live schema. SQLite on a file, then PostgreSQL when `ORM_PG_URL` is set.

use super::{common, scratch};

use loco_orm::fixtures::{identify, FixtureFolder};
use loco_orm::prelude::*;
use loco_orm::{raw, Dialect};

#[model(table_name = "ff_users")]
pub struct FfUser {
    pub id: Id<FfUser>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "ff_posts")]
pub struct FfPost {
    pub id: Id<FfPost>,
    pub user_id: Id<FfUser>,
    pub title: String,
    pub published_at: Option<Timestamp>,
}

async fn schema(db: &Db) -> Result<()> {
    let (pk, stamp) = match db.dialect() {
        Dialect::Sqlite => ("INTEGER PRIMARY KEY AUTOINCREMENT", "datetime"),
        _ => ("bigserial PRIMARY KEY", "timestamptz"),
    };
    for table in ["ff_pictures", "ff_comments", "ff_posts", "ff_users"] {
        raw::execute(&format!("DROP TABLE IF EXISTS {table}"))
            .run()
            .on(db)
            .await?;
    }
    for sql in [
        format!(
            "CREATE TABLE ff_users (id {pk}, name TEXT NOT NULL, \
             created_at {stamp} NOT NULL, updated_at {stamp} NOT NULL)"
        ),
        format!(
            "CREATE TABLE ff_posts (id {pk}, user_id BIGINT NOT NULL REFERENCES ff_users(id), \
             title TEXT NOT NULL, published_at {stamp})"
        ),
        format!(
            "CREATE TABLE ff_comments (id {pk}, post_id BIGINT NOT NULL REFERENCES ff_posts(id), \
             user_id BIGINT NOT NULL REFERENCES ff_users(id), body TEXT NOT NULL)"
        ),
        format!(
            "CREATE TABLE ff_pictures (id {pk}, imageable_id BIGINT NOT NULL, \
             imageable_type TEXT NOT NULL, caption TEXT NOT NULL)"
        ),
    ] {
        raw::execute(&sql).run().on(db).await?;
    }
    Ok(())
}

fn folder(name: &str) -> std::path::PathBuf {
    let dir = scratch::path(format!("{name}_{}", std::process::id())).to_path_buf();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("fixture dir");
    let files = [
        // File order (comments, posts, users) is children first: the load reorders.
        (
            "ff_comments.yml",
            "nice: { post: hello, user: ann, body: Nice }\n",
        ),
        (
            "ff_posts.yml",
            "hello: { user: ann, title: Hello, published_at: 2026-01-01T00:00:00Z }\n\
             draft: { user: ann, title: $LABEL }\n",
        ),
        (
            "ff_users.yml",
            "ann: { name: Ann }\nbob: { id: 42, name: Bob }\n",
        ),
        (
            "ff_pictures.yml",
            "cover: { imageable: hello (FfPost), caption: Cover }\n",
        ),
    ];
    for (file, body) in files {
        std::fs::write(dir.join(file), body).expect("fixture file");
    }
    dir
}

async fn run(db: &Db, dir: &std::path::Path) -> Result<()> {
    schema(db).await?;
    let fixtures = FixtureFolder::read(dir)?;
    assert_eq!(fixtures.labels("ff_posts"), ["hello", "draft"]);

    // Rows already there are replaced, as Rails empties a fixture table first.
    FfUser::new()
        .set(FfUser::name, "stale")
        .set(FfUser::created_at, db.now())
        .set(FfUser::updated_at, db.now())
        .create()
        .on(db)
        .await?;
    assert_eq!(fixtures.load().on(db).await?, 6);
    assert_eq!(FfUser::query().count().on(db).await?, 2);

    let ann = fixtures.get::<FfUser>("ann").on(db).await?;
    assert_eq!(
        ann.id,
        Id::new(identify("ann")),
        "the id is the label's hash"
    );
    let bob = fixtures.get::<FfUser>("bob").on(db).await?;
    assert_eq!(bob.id, Id::new(42), "a row that gives its id keeps it");
    let hello = fixtures.get::<FfPost>("hello").on(db).await?;
    assert_eq!(hello.user_id, ann.id, "`user: ann` is ann's id");
    assert!(hello.published_at.is_some());
    let draft = fixtures.get::<FfPost>("draft").on(db).await?;
    assert_eq!(draft.title, "draft", "`$LABEL` is the label");
    assert!(fixtures.get::<FfPost>("nope").on(db).await.is_err());

    let (kind,): (String,) = raw::query("SELECT imageable_type FROM ff_pictures")
        .one()
        .on(db)
        .await?;
    assert_eq!(kind, "FfPost");

    // The next plain insert does not collide with a fixture id.
    FfUser::new()
        .set(FfUser::name, "new")
        .set(FfUser::created_at, db.now())
        .set(FfUser::updated_at, db.now())
        .create()
        .on(db)
        .await?;

    // A key that is neither a column nor a reference is refused, naming it.
    std::fs::write(dir.join("ff_users.yml"), "ann: { nickname: A }\n").expect("rewrite");
    let err = FixtureFolder::read(dir)?
        .load()
        .on(db)
        .await
        .expect_err("unknown key");
    assert!(err.to_string().contains("nickname"), "{err}");
    assert!(
        err.to_string()
            .contains("columns are `id`, `name`, `created_at`, `updated_at`"),
        "{err}"
    );

    // A reference to a label that is not there says which one, and nothing is left behind.
    for (posts, wanted) in [
        (
            "hello: { user: anne, title: Hello }\n",
            "configuration: fixtures ff_posts `hello`: `user: anne` names no row: the ff_users \
             fixtures have no `anne`, they have `ann`, `bob`",
        ),
        (
            "hello: { user: bob, title: Hello }\n",
            "configuration: fixtures ff_posts `hello`: `user: bob` does not find the ff_users row \
             `bob`, because that row gives its own `id`: write the column with that id, 42, or \
             leave the `id` out of the row",
        ),
        (
            "hello: { user_id: 7, title: Hello }\n",
            "Foreign key violations found in your fixture data",
        ),
    ] {
        std::fs::write(
            dir.join("ff_users.yml"),
            "ann: { name: Ann }\nbob: { id: 42, name: Bob }\n",
        )
        .expect("rewrite");
        std::fs::write(dir.join("ff_posts.yml"), posts).expect("rewrite");
        let fixtures = FixtureFolder::read(dir)?;
        let err = db
            .transaction(async |tx| fixtures.load().on(tx).await)
            .await
            .expect_err("a dangling reference");
        assert!(err.to_string().contains(wanted), "{err}");
    }

    // A folder that does not exist holds no fixtures.
    assert!(FixtureFolder::read(dir.join("missing"))?
        .table_names()
        .is_empty());
    Ok(())
}

#[tokio::test]
async fn st_fixture_folder() -> Result<()> {
    let path = scratch::path(format!("st_fixture_folder_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", path.to_path_buf().display());
    let db = Db::connect(&url).await?;
    run(&db, &folder("st_fixture_folder_sqlite")).await?;
    if let Some(db) = common::pg("st_fixture_folder").await {
        run(&db, &folder("st_fixture_folder_pg")).await?;
    }
    Ok(())
}
