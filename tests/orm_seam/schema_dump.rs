//! `db schema dump`, `db schema load` and `db prepare` of an app that has `Hooks::schema`.

use std::path::Path as FsPath;

use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    boot::{create_app, create_context, run_db, BootResult, RunDbCommand, StartMode},
    config::Config,
    controller::RouteSet,
    db,
    environment::Environment,
    orm::{
        self,
        migrate::{Change, MigrationState, Migrations, Schema},
        raw,
    },
    prelude::*,
    task::Tasks,
};

use super::{on_each_dialect, TestDb};

/// The file `db schema dump` wrote, compiled as the documentation of `Hooks::schema` says.
/// `BLESS_SCHEMA_DUMP=1` rewrites it.
mod schema {
    include!("schema_dump/schema.rs");
}

const SCHEMA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/orm_seam/schema_dump/schema.rs"
);

struct CreateAuthors;
impl Change for CreateAuthors {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name");
            t.json("settings").null();
            t.timestamps();
            t.index("name").unique();
        });
    }
}

struct CreateBooks;
impl Change for CreateBooks {
    fn change(&self, s: &mut Schema) {
        s.create_table("books", |t| {
            t.id();
            t.string("title");
            t.bigint("copies").default(5_000_000_000_i64);
            t.bigint("author_id");
        });
        s.add_foreign_key("books", "authors")
            .on_delete(orm::migrate::OnDelete::Cascade);
    }
}

struct AddNicknames;
impl Change for AddNicknames {
    fn change(&self, s: &mut Schema) {
        s.add_column("authors", "nickname", |c| {
            c.string().null();
        });
    }
}

/// The app at the time of its first `N` migrations. The schema holds two.
struct App<const N: usize>;

impl<const N: usize> Hooks for App<N> {
    fn app_name() -> &'static str {
        "schema_dump"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    fn routes(_routes: &mut RouteSet) {}

    fn tasks(_tasks: &mut Tasks) {}

    fn jobs(_jobs: &mut loco_rs::jobs::Jobs) {}

    fn migrations() -> Migrations {
        let mut migrations =
            Migrations::new().add(20_240_101_000_001, "create_authors", CreateAuthors);
        if N > 1 {
            migrations = migrations.add(20_240_101_000_002, "create_books", CreateBooks);
        }
        if N > 2 {
            migrations = migrations.add(20_240_101_000_003, "add_nicknames", AddNicknames);
        }
        migrations
    }

    fn schema() -> Option<fn(&mut Schema)> {
        Some(schema::schema)
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &FsPath) -> Result<()> {
        Ok(())
    }
}

async fn context(test_db: &TestDb) -> AppContext {
    let mut config = test_db.config();
    config.database.auto_migrate = false;
    create_context::<App<3>>(&Environment::Test, config)
        .await
        .unwrap()
}

async fn exec(ctx: &AppContext, sql: &str) {
    raw::execute(sql).run().on(&ctx.db).await.unwrap();
}

async fn authors(ctx: &AppContext) -> i64 {
    raw::query::<(i64,)>("SELECT COUNT(*) FROM authors")
        .one()
        .on(&ctx.db)
        .await
        .unwrap()
        .0
}

const ADD_AUTHOR: &str = "INSERT INTO authors (name, created_at, updated_at) \
                          VALUES ('Ann', '2024-01-01 00:00:00', '2024-01-01 00:00:00')";

/// The dump is a file that compiles in an app whose only ORM is `loco_rs::orm`.
#[tokio::test]
async fn the_dump_is_the_compiled_schema() {
    on_each_dialect(|test_db| async move {
        let ctx = context(&test_db).await;
        run_db::<App<2>>(&ctx, RunDbCommand::Migrate).await.unwrap();
        let dump = db::dump_schema(&ctx.db).await.unwrap();
        assert_eq!(dump.not_dumped, Vec::<String>::new());
        let text = dump.render();
        assert!(!text.contains("loco_orm"), "{text}");
        if std::env::var_os("BLESS_SCHEMA_DUMP").is_some() {
            std::fs::write(SCHEMA, &text).unwrap();
        }
        assert_eq!(text, std::fs::read_to_string(SCHEMA).unwrap());

        // `db schema load` builds the same database and leaves the third migration to run.
        run_db::<App<3>>(&ctx, RunDbCommand::SchemaLoad)
            .await
            .unwrap();
        assert_eq!(db::dump_schema(&ctx.db).await.unwrap().render(), text);
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// The schema is older than the code, so the newest migration still runs.
#[tokio::test]
async fn prepare_runs_what_the_schema_lacks() {
    on_each_dialect(|test_db| async move {
        let ctx = context(&test_db).await;
        run_db::<App<3>>(&ctx, RunDbCommand::Prepare).await.unwrap();
        exec(&ctx, "SELECT nickname FROM authors").await;
        let rows = db::status::<App<3>>(&ctx.db).await.unwrap();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.state == MigrationState::Applied));
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// Tables without recorded versions: `prepare` says so and touches nothing.
#[tokio::test]
async fn prepare_never_drops_a_table() {
    on_each_dialect(|test_db| async move {
        let ctx = context(&test_db).await;
        run_db::<App<3>>(&ctx, RunDbCommand::Migrate).await.unwrap();
        exec(&ctx, ADD_AUTHOR).await;
        for lose in [
            "DELETE FROM schema_migrations",
            "DROP TABLE schema_migrations",
        ] {
            exec(&ctx, lose).await;
            let err = run_db::<App<3>>(&ctx, RunDbCommand::Prepare)
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains("authors, books"), "{err}");
            assert_eq!(authors(&ctx).await, 1, "after {lose}");
        }
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// The database is ahead of the code: nothing changes, and `prepare` is no error, as in Rails.
#[tokio::test]
async fn prepare_accepts_a_database_ahead_of_the_code() {
    on_each_dialect(|test_db| async move {
        let ctx = context(&test_db).await;
        run_db::<App<3>>(&ctx, RunDbCommand::Migrate).await.unwrap();
        exec(&ctx, ADD_AUTHOR).await;
        run_db::<App<1>>(&ctx, RunDbCommand::Prepare).await.unwrap();
        assert_eq!(authors(&ctx).await, 1);
        let rows = db::status::<App<1>>(&ctx.db).await.unwrap();
        assert_eq!(rows.len(), 3);
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}
