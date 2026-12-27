//! `cargo loco doctor` and what the PostgreSQL user of the app may do.

use loco_orm::raw;
use loco_rs::{
    boot::{create_app, BootResult, StartMode},
    describe::Models,
    doctor::{run_all, Check, CheckStatus, Resource},
};

use super::*;

#[model(table_name = "Right notes")]
pub struct Remark {
    pub id: Id<Remark>,
}

#[model(table_name = "right_books")]
pub struct Volume {
    pub id: Id<Volume>,
}

/// A view in the database.
#[model(view, table_name = "right_shelves")]
pub struct Shelf {
    #[primary_key]
    pub id: Id<Shelf>,
}

/// A table that the app only reads.
#[model(view, table_name = "right_rates")]
pub struct Rate {
    #[primary_key]
    pub id: Id<Rate>,
}

struct Create;
impl Change for Create {
    fn change(&self, s: &mut Schema) {
        for table in ["Right notes", "right_books", "right_rates"] {
            s.create_table(table, |t| {
                t.id();
            });
        }
        s.execute("CREATE VIEW right_shelves AS SELECT id FROM right_books");
    }
}

struct App;

impl Hooks for App {
    fn app_name() -> &'static str {
        "rights"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    fn routes(_routes: &mut RouteSet) {}

    fn models(models: &mut Models) {
        models
            .register::<Remark>()
            .register::<Volume>()
            .register::<Shelf>()
            .register::<Rate>();
    }

    fn migrations() -> Migrations {
        Migrations::new().add(20_240_101_000_001, "create_right_tables", Create)
    }
}

async fn run(ctx: &AppContext, sql: &str) {
    raw::execute(sql).run().on(&ctx.db).await.unwrap();
}

/// The check that doctor makes as `role`.
async fn checked(ctx: &AppContext, config: &Config, role: &str) -> Check {
    let mut config = config.clone();
    let (_, server) = config.database.uri.split_once('@').unwrap();
    config.database.uri = format!("postgres://{role}:right@{server}");
    let clock = loco_rs::clock::Clock::system();
    let mut ctx = ctx.clone();
    ctx.db = db::connect(&config.database, &clock).await.unwrap();
    ctx.config = config;
    let check = run_all::<App>(&ctx, true).await.unwrap();
    ctx.db.close().await;
    let mut check = check;
    check
        .remove(&Resource::Rights)
        .expect("a check of the rights")
}

#[tokio::test]
async fn doctor_names_the_tables_the_user_has_no_right_to() {
    let Some(test_db) = TestDb::new(Dialect::Postgres).await else {
        eprintln!("skipping Postgres: ORM_PG_URL is not set");
        return;
    };
    let config = test_db.config();
    let boot = create_app::<App>(StartMode::ServerOnly, &Environment::Test, config.clone());
    let ctx = boot.await.unwrap().app_context;
    // Roles belong to the server.
    let role = |name: &str| format!("right-{name}-{}", std::process::id());
    let [nothing, migrations, reader, group, member] =
        ["nothing", "migrations", "reader", "group", "member"].map(role);
    for role in [&nothing, &migrations, &reader, &group, &member] {
        run(
            &ctx,
            &format!("CREATE ROLE \"{role}\" LOGIN PASSWORD 'right'"),
        )
        .await;
    }
    for sql in [
        format!("GRANT SELECT ON schema_migrations TO \"{migrations}\""),
        format!("GRANT SELECT ON ALL TABLES IN SCHEMA public TO \"{reader}\""),
        format!("GRANT ALL ON ALL TABLES IN SCHEMA public TO \"{group}\""),
        format!("GRANT \"{group}\" TO \"{member}\""),
    ] {
        run(&ctx, &sql).await;
    }

    for role in [&nothing, &migrations] {
        let check = checked(&ctx, &config, role).await;
        assert_eq!(check.status, CheckStatus::NotOk);
        assert_eq!(check.message, "rights: 4 table(s) cannot be read");
        let all = "\"Right notes\", \"right_books\", \"right_rates\", \"right_shelves\"";
        let written = "\"Right notes\", \"right_books\"";
        assert_eq!(
            check.description.unwrap(),
            format!(
                "`{role}` may not read {all}. Run as their owner: GRANT SELECT ON {all} TO \"{role}\";\n   \
                 `{role}` has no DELETE, INSERT, UPDATE on {written}. If the app writes to them: \
                 GRANT DELETE, INSERT, UPDATE ON {written} TO \"{role}\";"
            )
        );
    }

    let check = checked(&ctx, &config, &reader).await;
    assert_eq!(check.status, CheckStatus::NotConfigure);
    assert!(check.valid());
    let grant = check.description.unwrap();
    let (_, grant) = grant.split_once("to them: ").unwrap();
    // The command it gives is one that works.
    run(&ctx, grant).await;
    for role in [&reader, &member] {
        let check = checked(&ctx, &config, role).await;
        assert_eq!(check.status, CheckStatus::Ok, "{check}");
        let message = format!("rights: `{role}` may read and write 4 table(s)");
        assert_eq!((check.message, check.description), (message, None));
    }

    for role in [&nothing, &migrations, &reader, &member, &group] {
        run(&ctx, &format!("DROP OWNED BY \"{role}\"")).await;
        run(&ctx, &format!("DROP ROLE \"{role}\"")).await;
    }
    ctx.db.close().await;
    test_db.drop_db().await;
}
