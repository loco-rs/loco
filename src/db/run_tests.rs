//! What `cargo loco db` and the boot say about migrations, on both databases.

use std::sync::{Arc, Mutex};

use loco_orm::{
    migrate::{prelude::*, Mark, MigrationState, Migrator},
    raw, Db,
};

use super::{
    check_unapplied, converge, create_if_missing, dump_schema, explain_queue_refusal,
    refuse_missing_file, refuse_old,
    runs::{repair_with, rollback_with, MigrationFailed, Runs},
    unapplied_line, unapplied_migrations,
};
use crate::{
    app::{AppContext, Hooks},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::RouteSet,
    doctor::CheckStatus,
    environment::Environment,
    errors::Error,
    task::Tasks,
    tests_cfg::{app::get_app_context, config::test_config, postgres::setup_postgres_database},
    Result,
};

struct Posts;
impl Change for Posts {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title");
        });
    }
}

struct TitleIndex;
impl Change for TitleIndex {
    fn change(&self, s: &mut Schema) {
        s.add_index("posts", ["title"]);
    }
}

struct Broken;
impl Change for Broken {
    fn change(&self, s: &mut Schema) {
        s.add_index("nowhere", ["title"]);
    }
}

/// Stops after its first operation.
struct Half;
impl Change for Half {
    fn change(&self, s: &mut Schema) {
        s.add_index("posts", ["title"]);
        s.add_index("nowhere", ["title"]);
    }
    fn transactional(&self) -> bool {
        false
    }
}

struct Concurrent;
impl Change for Concurrent {
    fn change(&self, s: &mut Schema) {
        s.add_index("posts", ["title"]).unique().concurrently();
    }
}

fn two() -> Migrations {
    Migrations::new()
        .add(1, "posts", Posts)
        .add(2, "title_index", TitleIndex)
}

struct App;
impl Hooks for App {
    fn app_name() -> &'static str {
        "TEST"
    }
    fn routes(_routes: &mut RouteSet) {}
    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        Box::pin(create_app::<Self>(mode, environment, config)).await
    }
    fn tasks(_tasks: &mut Tasks) {}
    fn migrations() -> Migrations {
        two()
    }
    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }
}

/// Run `test` on an empty SQLite database, then on an empty PostgreSQL one.
async fn on_both(test: impl AsyncFn(&Db)) {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    test(&db).await;
    db.close().await;
    let (url, _postgres) = setup_postgres_database().await;
    let db = Db::connect(&url).await.unwrap();
    test(&db).await;
    db.close().await;
}

fn runs(db: &Db, migrations: Migrations) -> Runs<'_> {
    Runs::new(db, Migrator::new(db, migrations))
}

async fn up(db: &Db, migrations: Migrations) -> Result<()> {
    let runs = runs(db, migrations);
    runs.finish(runs.migrator.up()).await.map(|_| ())
}

async fn rollback(db: &Db, migrations: Migrations, steps: Option<u32>) -> Result<Vec<String>> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    rollback_with(runs(db, migrations), steps, |line| {
        lines.lock().unwrap().push(line.to_string());
    })
    .await?;
    let lines = lines.lock().unwrap().clone();
    Ok(lines)
}

async fn repair(db: &Db, migrations: Migrations, mark: Option<Mark>) -> Result<Vec<String>> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    repair_with(runs(db, migrations), mark, |line| {
        lines.lock().unwrap().push(line.to_string());
    })
    .await?;
    let lines = lines.lock().unwrap().clone();
    Ok(lines)
}

async fn applied(db: &Db, migrations: Migrations) -> Vec<i64> {
    let status = Migrator::new(db, migrations).status().await.unwrap();
    status
        .iter()
        .filter(|s| s.state == MigrationState::Applied)
        .map(|s| s.version)
        .collect()
}

async fn sql(db: &Db, text: &str) {
    raw::execute(text).run().on(db).await.unwrap();
}

#[tokio::test]
async fn an_error_names_the_migration_that_failed() {
    on_both(async |db| {
        let err = up(db, two().add(3, "broken", Broken)).await.unwrap_err();
        let text = err.to_string();
        assert!(
            text.starts_with("migration 3 broken failed, and nothing of it was kept: "),
            "{text}"
        );
        assert!(text.contains("nowhere"), "{text}");
        let Error::Any(any) = &err else {
            panic!("{err:?}");
        };
        let failed = any.downcast_ref::<MigrationFailed>().unwrap();
        assert_eq!((failed.version, failed.stopped), (3, false));
        assert_eq!(applied(db, two()).await, [1, 2]);
    })
    .await;
}

#[tokio::test]
async fn a_rollback_after_an_undone_failure_does_not_take_the_one_before() {
    on_both(async |db| {
        let all = || two().add(3, "broken", Broken);
        up(db, all()).await.unwrap_err();
        for _ in 0..2 {
            let refused = rollback(db, all(), None).await.unwrap_err().to_string();
            assert!(refused.contains("migration 3 broken failed"), "{refused}");
            assert!(refused.contains("2 title_index"), "{refused}");
            assert!(refused.contains("db rollback 1"), "{refused}");
        }
        assert_eq!(applied(db, two()).await, [1, 2]);

        // A number says what is meant, and the failure is then in the past.
        assert!(rollback(db, all(), Some(1)).await.unwrap().is_empty());
        assert_eq!(applied(db, two()).await, [1]);
        assert!(rollback(db, all(), None).await.unwrap().is_empty());
        assert!(applied(db, two()).await.is_empty());
    })
    .await;
}

#[tokio::test]
async fn a_rollback_after_the_failure_was_corrected_works() {
    on_both(async |db| {
        up(db, two().add(3, "broken", Broken)).await.unwrap_err();
        // Corrected, and run.
        up(db, two()).await.unwrap();
        assert!(rollback(db, two(), None).await.unwrap().is_empty());
        assert_eq!(applied(db, two()).await, [1]);

        up(db, two().add(3, "broken", Broken)).await.unwrap_err();
        // Removed from the code.
        assert!(rollback(db, two(), None).await.unwrap().is_empty());
        assert_eq!(applied(db, two()).await, [1]);
    })
    .await;
}

#[tokio::test]
async fn a_rollback_says_when_there_is_less_than_asked() {
    on_both(async |db| {
        up(db, two()).await.unwrap();
        let lines = rollback(db, two(), Some(0)).await.unwrap();
        assert_eq!(lines, ["Rolled back nothing: 0 migrations were asked for"]);
        let lines = rollback(db, two(), Some(5)).await.unwrap();
        assert_eq!(
            lines,
            ["Rolled back 2 of the 5 migrations asked for: no more are applied"]
        );
        for steps in [None, Some(3)] {
            let lines = rollback(db, two(), steps).await.unwrap();
            assert_eq!(lines, ["Nothing to roll back: no migration is applied"]);
        }
    })
    .await;
}

#[tokio::test]
async fn a_migration_that_stopped_half_way_names_the_repair_and_needs_a_decision() {
    on_both(async |db| {
        let all = || {
            Migrations::new()
                .add(1, "posts", Posts)
                .add(2, "half", Half)
        };
        let err = up(db, all()).await.unwrap_err().to_string();
        assert!(
            err.starts_with("migration 2 half stopped half way: "),
            "{err}"
        );
        assert!(err.contains("cargo loco db migrations repair"), "{err}");
        for later in [
            up(db, all()).await.unwrap_err().to_string(),
            rollback(db, all(), None).await.unwrap_err().to_string(),
        ] {
            assert!(later.contains("migration 2"), "{later}");
            assert!(later.contains("cargo loco db migrations repair"), "{later}");
        }

        // Its index is there, so nothing is decided for the user.
        let refused = repair(db, all(), None).await.unwrap_err().to_string();
        assert!(refused.contains("Operations that ran: "), "{refused}");
        assert!(refused.contains("--reverted"), "{refused}");
        assert!(refused.contains("--applied"), "{refused}");

        let lines = repair(db, all(), Some(Mark::Applied)).await.unwrap();
        assert_eq!(lines, ["Recorded migration 2 half as applied"]);
        assert_eq!(applied(db, all()).await, [1, 2]);
        let lines = repair(db, all(), None).await.unwrap();
        assert!(lines[0].starts_with("Nothing to repair"), "{lines:?}");
    })
    .await;
}

#[tokio::test]
async fn repair_clears_a_concurrent_index_that_failed() {
    let (url, _postgres) = setup_postgres_database().await;
    let db = Db::connect(&url).await.unwrap();
    let all = || {
        Migrations::new()
            .add(1, "posts", Posts)
            .add(2, "unique_title", Concurrent)
    };
    up(&db, Migrations::new().add(1, "posts", Posts))
        .await
        .unwrap();
    sql(&db, "INSERT INTO posts (title) VALUES ('a'), ('a')").await;
    let err = up(&db, all()).await.unwrap_err().to_string();
    assert!(err.contains("cargo loco db migrations repair"), "{err}");

    let lines = repair(&db, all(), None).await.unwrap();
    assert_eq!(
        lines,
        [
            "Dropped the invalid index 'index_posts_on_title' that migration 2 unique_title left",
            "Recorded migration 2 unique_title as not applied: `cargo loco db migrate` runs it",
        ]
    );
    sql(&db, "DELETE FROM posts WHERE id = 2").await;
    up(&db, all()).await.unwrap();
    assert_eq!(applied(&db, all()).await, [1, 2]);
    db.close().await;
}

#[tokio::test]
async fn a_first_migration_that_finds_its_table_points_at_the_records() {
    on_both(async |db| {
        sql(db, "CREATE TABLE posts (id bigint)").await;
        let err = up(db, two()).await.unwrap_err().to_string();
        assert!(err.contains("cargo loco db migrations import"), "{err}");
        assert!(err.contains("`seaql_migrations`"), "{err}");
    })
    .await;
}

#[tokio::test]
async fn what_is_not_applied_is_named() {
    on_both(async |db| {
        let message = unapplied_migrations::<App>(db).await.unwrap().unwrap();
        assert_eq!(
            message,
            "2 migrations are not applied to the database: 1 posts, 2 title_index. Run `cargo \
             loco db migrate`"
        );
        assert_eq!(
            check_unapplied(crate::app::object::hooks_of::<App>(), db)
                .await
                .status,
            CheckStatus::NotOk
        );

        up(db, Migrations::new().add(1, "posts", Posts))
            .await
            .unwrap();
        let message = unapplied_migrations::<App>(db).await.unwrap().unwrap();
        assert!(message.starts_with("1 migration is not"), "{message}");

        up(db, two()).await.unwrap();
        assert_eq!(unapplied_migrations::<App>(db).await.unwrap(), None);
        assert_eq!(
            check_unapplied(crate::app::object::hooks_of::<App>(), db)
                .await
                .status,
            CheckStatus::Ok
        );
    })
    .await;
}

#[tokio::test]
async fn a_stopped_migration_is_named_before_the_pending_ones() {
    on_both(async |db| {
        let all = || {
            Migrations::new()
                .add(1, "posts", Posts)
                .add(2, "half", Half)
                .add(3, "title_index", TitleIndex)
        };
        up(db, all()).await.unwrap_err();
        let status = Migrator::new(db, all()).status().await.unwrap();
        let message = unapplied_line(&status).unwrap();
        assert!(
            message.starts_with("migration 2 half stopped half way"),
            "{message}"
        );
    })
    .await;
}

#[tokio::test]
async fn a_boot_without_auto_migrate_refuses_a_database_of_loco_1x() {
    on_both(async |db| {
        let mut ctx = get_app_context().await;
        ctx.db = db.clone();
        let mut config = test_config().database;
        config.auto_migrate = false;
        config.dangerously_recreate = false;
        config.dangerously_truncate = false;
        // Pending migrations are a warning.
        converge::<App>(&ctx, &config).await.unwrap();

        sql(
            db,
            "CREATE TABLE seaql_migrations (version varchar(255) PRIMARY KEY, applied_at bigint)",
        )
        .await;
        sql(
            db,
            "INSERT INTO seaql_migrations VALUES ('m20240101_000001_posts', 1)",
        )
        .await;
        let refused = converge::<App>(&ctx, &config)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("cargo loco db migrations import"),
            "{refused}"
        );
    })
    .await;
}

/// A task, the scheduler and the seeds write too: none runs beside records or values of Loco 1.x.
#[tokio::test]
async fn an_old_database_is_refused_outside_of_the_server_too() {
    let mut ctx = get_app_context().await;
    let db = Db::connect("sqlite::memory:").await.unwrap();
    ctx.db = db.clone();
    let mut config = test_config().database;
    config.auto_migrate = false;
    config.dangerously_recreate = false;
    config.dangerously_truncate = false;
    let hooks = crate::app::object::hooks_of::<App>();
    for text in [
        "CREATE TABLE seaql_migrations (version varchar(255) PRIMARY KEY, applied_at bigint)",
        "INSERT INTO seaql_migrations VALUES ('m20240101_000001_posts', 1)",
        "CREATE TABLE users (id integer PRIMARY KEY, pid uuid_text)",
        "INSERT INTO users VALUES (1, x'67e5504410b1426f9247bb680e5fe0c8')",
    ] {
        sql(&db, text).await;
    }
    let refused = async |hint: &str| {
        let started = converge::<App>(&ctx, &config).await;
        let name = "any".to_string();
        let vars = crate::task::Vars::default();
        let task = crate::boot::run_task::<App>(&ctx, Some(&name), &vars);
        for refused in [started, task.await, refuse_old(hooks, &db).await] {
            let refused = refused.unwrap_err().to_string();
            assert!(refused.contains(hint), "{refused}");
        }
    };
    refused("cargo loco db migrations import").await;

    sql(
        &db,
        "CREATE TABLE schema_migrations (version varchar PRIMARY KEY)",
    )
    .await;
    sql(
        &db,
        "INSERT INTO schema_migrations VALUES ('20240101000001')",
    )
    .await;
    refused("users.pid holds values written by Loco 1.x").await;

    sql(
        &db,
        "UPDATE users SET pid = '67e55044-10b1-426f-9247-bb680e5fe0c8'",
    )
    .await;
    converge::<App>(&ctx, &config).await.unwrap();
    refuse_old(hooks, &db).await.unwrap();
}

#[tokio::test]
async fn prepare_needs_no_right_to_create_a_database_that_is_there() {
    let (url, _postgres) = setup_postgres_database().await;
    let admin = Db::connect(&url).await.unwrap();
    let role = format!("loco_no_createdb_{}", std::process::id());
    sql(
        &admin,
        &format!("CREATE ROLE {role} LOGIN PASSWORD 'secret'"),
    )
    .await;
    let (_, server) = url.rsplit_once('@').unwrap();
    let limited = format!("postgres://{role}:secret@{server}");
    let present = create_if_missing(&limited).await;
    let missing = create_if_missing(&format!("{limited}_missing")).await;
    sql(&admin, &format!("DROP ROLE {role}")).await;
    admin.close().await;

    assert_eq!(present.unwrap(), None);
    let missing = missing.unwrap_err().to_string();
    assert!(
        missing.contains("permission denied to create database"),
        "{missing}"
    );
}

/// Runs `test` as a new user of an empty database, who has no right but to connect.
async fn as_a_user_without_rights(name: &str, test: impl AsyncFn(&Db, &Db, &str, &str)) {
    let (url, _postgres) = setup_postgres_database().await;
    let admin = Db::connect(&url).await.unwrap();
    let role = format!("loco_{name}_{}", std::process::id());
    sql(
        &admin,
        &format!("CREATE ROLE {role} LOGIN PASSWORD 'secret'"),
    )
    .await;
    // As PostgreSQL 15 and later have it by themselves.
    sql(&admin, "REVOKE CREATE ON SCHEMA public FROM PUBLIC").await;
    let (_, server) = url.rsplit_once('@').unwrap();
    let database = server.rsplit_once('/').unwrap().1;
    let database = database.split('?').next().unwrap();
    let db = Db::connect(&format!("postgres://{role}:secret@{server}"))
        .await
        .unwrap();
    test(&db, &admin, &role, database).await;
    db.close().await;
    sql(&admin, &format!("DROP OWNED BY {role}")).await;
    sql(&admin, &format!("DROP ROLE {role}")).await;
    admin.close().await;
}

#[tokio::test]
async fn a_user_who_may_not_migrate_is_told_what_to_grant() {
    as_a_user_without_rights("no_create", async |db, admin, role, database| {
        let err = up(db, two()).await.unwrap_err().to_string();
        let grant = format!("GRANT USAGE, CREATE ON SCHEMA \"public\" TO \"{role}\"");
        assert_eq!(
            err,
            format!(
                "migration 1 posts failed, and nothing of it was kept: database error: permission denied for \
                 schema public. The user \"{role}\" may not do this in the database \
                 \"{database}\". As its owner or a superuser, connected to that database, run: \
                 {grant};"
            )
        );
        // Outside a migration the command's hint says it.
        #[cfg(feature = "cli")]
        {
            let err = raw::execute("CREATE TABLE denied (id bigint)").run().on(db).await;
            let err = crate::cli::output::CliError::from(crate::Error::from(err.unwrap_err()));
            assert_eq!(err.code, "permission_denied");
            assert!(err.hint.unwrap().contains("GRANT USAGE, CREATE ON SCHEMA"));
        }
        // It is enough.
        sql(admin, &grant).await;
        up(db, two()).await.unwrap();
    })
    .await;
}

/// PostgreSQL refuses `CREATE TABLE IF NOT EXISTS` to this user even for a table that is there.
#[cfg(feature = "auth")]
#[tokio::test]
async fn the_tables_that_prepare_made_serve_a_user_who_may_create_none() {
    use crate::{
        auth::session_store,
        boot::{run_db, RunDbCommand},
        config::{Auth, CacheConfig, SessionConfig, SessionStoreKind},
    };

    async fn context(db: &Db) -> AppContext {
        let mut ctx = get_app_context().await;
        ctx.queue_provider = None;
        ctx.db = db.clone();
        ctx.config.cache = CacheConfig::Database(Default::default());
        ctx.config.auth = Some(Auth {
            session: Some(SessionConfig {
                store: SessionStoreKind::Database,
                secret: Some("a-fixed-test-secret-for-the-session-store".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        });
        ctx.cache = crate::cache::create_cache_provider_with_db(&ctx.config, &ctx.db)
            .await
            .unwrap();
        ctx
    }

    as_a_user_without_rights("no_tables", async |db, admin, role, _| {
        let refused = crate::cache::converge(&context(db).await).await;
        let refused = refused.unwrap_err().to_string();
        assert!(refused.contains("`loco_cache`"), "{refused}");
        assert!(refused.contains("permission denied"), "{refused}");

        let owner = context(admin).await;
        run_db::<crate::tests_cfg::db::AppHook>(&owner, RunDbCommand::Migrate)
            .await
            .unwrap();
        sql(
            admin,
            &format!(
                "GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO {role}"
            ),
        )
        .await;

        let limited = context(db).await;
        crate::cache::converge(&limited).await.unwrap();
        limited.cache.insert("key", &"value").await.unwrap();
        let kept: Option<String> = limited.cache.get("key").await.unwrap();
        assert_eq!(kept.as_deref(), Some("value"));
        let sessions = session_store::of(&limited).await.unwrap();
        assert_eq!(sessions.revoke_user("nobody").await.unwrap(), 0);
    })
    .await;
}

#[test]
fn a_refused_queue_database_is_named_with_its_user() {
    let mut config = test_config();
    config.database.uri = "postgres://ann:pw@localhost/shop?sslmode=disable".to_string();
    let refused = |text: &str| explain_queue_refusal(Error::Message(text.to_string()), &config);
    let text = refused("error returned from database: permission denied for schema public");
    assert_eq!(
        text.to_string(),
        "cannot create the tables of the queue: error returned from database: permission denied \
         for schema public. The user \"ann\" may not do this in the database \"shop\". As its owner \
         or a superuser, connected to that database, run: GRANT USAGE, CREATE ON SCHEMA \
         \"public\" TO \"ann\";"
    );
    assert_eq!(refused("disk full").to_string(), "disk full");
}

/// The migration that failed is named, not the first one that is left.
#[tokio::test]
async fn a_user_who_does_not_own_a_table_is_told_so() {
    as_a_user_without_rights("no_owner", async |db, admin, role, _| {
        let grant = format!("GRANT USAGE, CREATE ON SCHEMA public TO {role}");
        sql(admin, &grant).await;
        sql(admin, "CREATE TABLE posts (id bigint, title text)").await;
        let index = Migrations::new().add(2, "title_index", TitleIndex);
        let err = up(db, index).await.unwrap_err().to_string();
        assert!(
            err.starts_with("migration 2 title_index failed, and nothing of it was kept: "),
            "{err}"
        );
        assert!(
            err.ends_with(&format!("run: ALTER TABLE \"posts\" OWNER TO \"{role}\";")),
            "{err}"
        );
    })
    .await;
}

#[tokio::test]
async fn processes_that_create_a_database_at_once_all_succeed() {
    let (url, _postgres) = setup_postgres_database().await;
    for round in 0..4 {
        let target = format!("{url}_race_{round}");
        let all: Vec<_> = (0..5)
            .map(|_| {
                let target = target.clone();
                tokio::spawn(async move { create_if_missing(&target).await })
            })
            .collect();
        let mut created = 0;
        let mut failed = Vec::new();
        for one in all {
            match one.await.unwrap() {
                Ok(message) => created += usize::from(message.is_some()),
                Err(err) => failed.push(err.to_string()),
            }
        }
        Db::drop_database(&target).await.unwrap();
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(created, 1);
    }
}

#[tokio::test]
async fn status_does_not_create_a_missing_sqlite_file() {
    let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    let file = dir.root.join("x.sqlite");
    let url = format!("sqlite://{}?mode=rwc", file.display());
    let refused = refuse_missing_file(&url).await.unwrap_err().to_string();
    assert!(refused.contains("cargo loco db prepare"), "{refused}");
    assert!(!file.exists());
    std::fs::write(&file, "").unwrap();
    refuse_missing_file(&url).await.unwrap();
    refuse_missing_file("sqlite::memory:").await.unwrap();
}

#[tokio::test]
async fn the_note_of_a_failure_is_not_in_the_schema_dump() {
    on_both(async |db| {
        up(db, two().add(3, "broken", Broken)).await.unwrap_err();
        let schema = dump_schema(db).await.unwrap().render();
        assert!(schema.contains("posts"), "{schema}");
        assert!(!schema.contains("ar_internal_metadata"), "{schema}");
    })
    .await;
}

/// Rails keeps `schema_migrations` and `ar_internal_metadata` under whatever name they have.
#[tokio::test]
async fn the_default_truncate_keeps_a_renamed_ledger() {
    struct Plain;
    impl Hooks for Plain {
        fn app_name() -> &'static str {
            "PLAIN"
        }
        fn routes(_routes: &mut RouteSet) {}
        async fn boot(
            mode: StartMode,
            environment: &Environment,
            config: Config,
        ) -> Result<BootResult> {
            Box::pin(create_app::<Self>(mode, environment, config)).await
        }
        fn tasks(_tasks: &mut Tasks) {}
    }
    let (url, _postgres) = setup_postgres_database().await;
    for url in ["sqlite::memory:", &url] {
        let metadata = loco_orm::migrate::InternalMetadata::new().table("facts");
        let options = loco_orm::ConnectOptions::new(url)
            .ledger_table("ledger")
            .internal_metadata(metadata);
        let db = Db::connect_with(options).await.unwrap();
        up(&db, two()).await.unwrap();
        sql(&db, "INSERT INTO posts (title) VALUES ('a')").await;
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.db = db.clone();
        Plain::truncate(&ctx).await.unwrap();
        let left: Vec<(i64,)> = raw::query("SELECT id FROM posts")
            .all()
            .on(&db)
            .await
            .unwrap();
        assert!(left.is_empty());
        assert_eq!(applied(&db, two()).await, [1, 2]);
        let schema = dump_schema(&db).await.unwrap().render();
        assert!(!schema.contains("\"ledger\""), "{schema}");
        assert!(!schema.contains("\"facts\""), "{schema}");
        db.close().await;
    }
}

#[tokio::test]
async fn status_reads_the_recorded_migrations_once() {
    on_both(async |db| {
        up(db, two()).await.unwrap();
        let (shown, sent) = db
            .scope(async {
                loco_orm::query_assertions::capture_queries(super::show_status(
                    crate::app::object::hooks_of::<App>(),
                    db,
                ))
                .await
            })
            .await;
        shown.unwrap();
        let reads: Vec<_> = sent
            .all
            .iter()
            .filter(|sql| sql.contains(r#"FROM "schema_migrations""#))
            .collect();
        assert_eq!(reads.len(), 1, "{:#?}", sent.all);
    })
    .await;
}

/// It is one of the migrations the table shows, and an error all the same.
#[tokio::test]
async fn status_fails_after_a_migration_that_stopped_half_way() {
    on_both(async |db| {
        up(db, two()).await.unwrap();
        super::show_status(crate::app::object::hooks_of::<App>(), db)
            .await
            .unwrap();
        sql(
            db,
            "UPDATE schema_migrations SET dirty = TRUE WHERE version = 2",
        )
        .await;
        let err = super::show_status(crate::app::object::hooks_of::<App>(), db)
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("migration 2 stopped half way"),
            "{err}"
        );
    })
    .await;
}

/// The database at `url`, migrated by the app in `environment`.
async fn migrated_in(environment: &Environment, url: &str) {
    let mut config = test_config().database;
    config.uri = url.to_string();
    let clock = crate::clock::Clock::system();
    let db = super::open_for(Some(environment), &config, &clock)
        .await
        .unwrap();
    up(&db, two()).await.unwrap();
    db.close().await;
}

/// Run `test` on the URL of a SQLite file and of a PostgreSQL database.
async fn on_both_urls(test: impl AsyncFn(&str)) {
    let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    let file = dir.root.join("app.sqlite");
    test(&format!("sqlite://{}?mode=rwc", file.display())).await;
    let (url, _postgres) = setup_postgres_database().await;
    test(&url).await;
}

/// Rails' `db:drop` runs `db:check_protected_environments` first: the environment is the one the database was
/// migrated in, not only the one the command runs in.
#[tokio::test]
async fn a_database_of_another_environment_is_not_dropped() {
    on_both_urls(async |url| {
        let mut config = test_config();
        config.queue = None;
        config.database.uri = url.to_string();
        for stored in [Environment::Production, Environment::Development] {
            migrated_in(&stored, url).await;
            for refused in [
                super::drop(url, &Environment::Test).await.map(|_| ()),
                super::drop_all(&config, &Environment::Test)
                    .await
                    .map(|_| ()),
            ] {
                let refused = refused.unwrap_err().to_string();
                assert!(refused.contains(&stored.to_string()), "{refused}");
            }
            assert!(Db::database_exists(url).await.unwrap(), "{url}");
        }
        migrated_in(&Environment::Test, url).await;
        super::drop_all(&config, &Environment::Test).await.unwrap();
        assert!(!Db::database_exists(url).await.unwrap(), "{url}");
    })
    .await;
}

/// A database that was migrated without the environment is not one to guess about.
#[tokio::test]
async fn a_database_without_an_environment_is_not_dropped() {
    on_both_urls(async |url| {
        let db = Db::connect(url).await.unwrap();
        up(&db, two()).await.unwrap();
        db.close().await;
        let refused = super::drop(url, &Environment::Test).await.unwrap_err();
        assert!(
            refused.to_string().contains("cargo loco db migrate"),
            "{refused}"
        );
        // As the message says.
        migrated_in(&Environment::Test, url).await;
        super::drop(url, &Environment::Test).await.unwrap();
    })
    .await;
}

/// The queue's database is looked at too, before the app's goes.
#[tokio::test]
async fn neither_database_goes_when_the_queues_is_another_environments() {
    let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    let uri = |name: &str| format!("sqlite://{}?mode=rwc", dir.root.join(name).display());
    let mut config = test_config();
    config.database.uri = uri("app.sqlite");
    let queue = format!("{{ kind: Sqlite, uri: '{}' }}", uri("queue.sqlite"));
    config.queue = Some(serde_yaml::from_str(&queue).unwrap());
    migrated_in(&Environment::Test, &uri("app.sqlite")).await;
    migrated_in(&Environment::Production, &uri("queue.sqlite")).await;
    super::drop_all(&config, &Environment::Test)
        .await
        .unwrap_err();
    assert!(dir.root.join("app.sqlite").exists());
    assert!(dir.root.join("queue.sqlite").exists());
}

/// `db reset`, `db truncate`, `db seed --reset` and `db schema load` empty a database as `db drop` does; the
/// switches of the config do it at boot.
#[tokio::test]
async fn a_database_of_another_environment_is_not_emptied() {
    use crate::boot::{run_db, RunDbCommand};
    on_both_urls(async |url| {
        migrated_in(&Environment::Production, url).await;
        let mut config = test_config();
        config.queue = None;
        config.database.uri = url.to_string();
        let test = Environment::Test;
        let ctx = crate::boot::create_context::<App>(&test, config.clone())
            .await
            .unwrap();
        sql(&ctx.db, "INSERT INTO posts (title) VALUES ('kept')").await;
        let commands = [
            RunDbCommand::Reset,
            RunDbCommand::MigrateReset,
            RunDbCommand::Truncate,
        ];
        for command in commands {
            let refused = run_db::<App>(&ctx, command).await.unwrap_err();
            assert!(refused.to_string().contains("production"), "{refused}");
        }
        for (recreate, truncate) in [(true, false), (false, true)] {
            let mut database = config.database.clone();
            database.auto_migrate = true;
            database.dangerously_recreate = recreate;
            database.dangerously_truncate = truncate;
            let refused = converge::<App>(&ctx, &database).await.unwrap_err();
            assert!(refused.to_string().contains("production"), "{refused}");
        }
        let kept: Vec<(i64,)> = raw::query("SELECT id FROM posts")
            .all()
            .on(&ctx.db)
            .await
            .unwrap();
        assert_eq!(kept.len(), 1, "{url}");
        ctx.db.close().await;

        migrated_in(&test, url).await;
        let ctx = crate::boot::create_context::<App>(&test, config.clone())
            .await
            .unwrap();
        run_db::<App>(&ctx, RunDbCommand::MigrateReset)
            .await
            .unwrap();
        let mut database = config.database.clone();
        database.dangerously_recreate = true;
        converge::<App>(&ctx, &database).await.unwrap();
        ctx.db.close().await;
    })
    .await;
}

#[tokio::test]
async fn a_version_given_to_another_migration_is_refused_until_it_is_settled() {
    on_both(async |db| {
        up(db, two()).await.unwrap();
        let swapped = || {
            Migrations::new()
                .add(1, "posts", Posts)
                .add(2, "another", Broken)
        };
        let migrator = Migrator::new(db, swapped());
        for refused in [
            up(db, swapped()).await.unwrap_err().to_string(),
            rollback(db, swapped(), Some(1))
                .await
                .unwrap_err()
                .to_string(),
            repair(db, swapped(), None).await.unwrap_err().to_string(),
            migrator.check_pending().await.unwrap_err().to_string(),
            migrator
                .run(2, Direction::Up)
                .await
                .unwrap_err()
                .to_string(),
            unapplied_line(&migrator.status().await.unwrap()).unwrap(),
        ] {
            assert!(
                refused.contains(
                    "migration 2 was applied as `title_index`, and the code has `another`"
                ),
                "{refused}"
            );
        }
        // The one below it is not concerned.
        assert!(migrator.up_to(1).await.unwrap().is_empty());

        let lines = repair(db, swapped(), Some(Mark::Applied)).await.unwrap();
        assert_eq!(
            lines,
            ["Recorded migration 2 another as applied; it was recorded as title_index"]
        );
        up(db, swapped()).await.unwrap();
        assert!(migrator
            .status()
            .await
            .unwrap()
            .iter()
            .all(|s| s.reused.is_none()));
        assert_eq!(
            repair(db, swapped(), Some(Mark::Applied)).await.unwrap(),
            ["Nothing to repair: no migration is recorded as stopped half way"]
        );
    })
    .await;
}

#[tokio::test]
async fn a_recorded_name_that_differs_in_spelling_or_is_missing_is_the_same_migration() {
    on_both(async |db| {
        up(db, two()).await.unwrap();
        for name in ["TitleIndex", ""] {
            let set = format!("UPDATE schema_migrations SET name = '{name}' WHERE version = 2");
            sql(db, &set).await;
            up(db, two()).await.unwrap();
        }
    })
    .await;
}
