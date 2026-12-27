use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::RouteSet,
    db,
    environment::Environment,
    jobs::Jobs,
    task::Tasks,
    Result,
};
use std::path::Path;

use crate::settings::AppSettings;
use crate::{
    initializers,
    jobs::{
        auth_mail_jobs::{MagicLinkMailJob, ResetMailJob, WelcomeMailJob},
        download_job::DownloadJob,
    },
    models::{session::Session, user::User},
    routes, tasks,
};

pub struct App;
impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn app_version() -> String {
        format!(
            "{} ({})",
            env!("CARGO_PKG_VERSION"),
            option_env!("BUILD_SHA")
                .or(option_env!("GITHUB_SHA"))
                .unwrap_or("dev")
        )
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![Box::new(
            initializers::view_engine::ViewEngineInitializer,
        )])
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        // Parse the `settings:` block once, so a typo in it fails boot rather
        // than the first request that reads it.
        ctx.settings::<AppSettings>()?;
        Ok(ctx)
    }

    fn routes(routes: &mut RouteSet) {
        routes::draw(routes);
    }

    fn jobs(jobs: &mut Jobs) {
        jobs.register::<DownloadJob>();
        jobs.register::<WelcomeMailJob>();
        jobs.register::<ResetMailJob>();
        jobs.register::<MagicLinkMailJob>();
    }

    #[allow(unused_variables)]
    fn tasks(tasks: &mut Tasks) {
        // tasks-inject (do not remove)
        tasks.register(tasks::user_create::UserCreate);
    }
    fn migrations() -> loco_rs::orm::migrate::Migrations {
        crate::migrations::all()
    }
    async fn truncate(ctx: &AppContext) -> Result<()> {
        db::truncate::<Session>(&ctx.db).await?;
        db::truncate::<User>(&ctx.db).await?;
        Ok(())
    }
    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        // Sample users, whose password anyone can read in `db/seeds`.
        if ctx.environment == Environment::Production {
            tracing::warn!("the sample data of db/seeds is not loaded in production");
            return Ok(());
        }
        db::seed::<User>(&ctx.db, &base.join("users.yaml")).await?;
        Ok(())
    }
}
