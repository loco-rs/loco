use crate::settings::AppSettings;
#[allow(unused_imports)]
use crate::{initializers, jobs::download_job::DownloadJob, models::user::User, routes, tasks};
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    boot::{create_app, BootResult, StartMode},
    cli,
    config::Config,
    controller::RouteSet,
    db,
    describe::Models,
    environment::Environment,
    jobs::Jobs,
    task::Tasks,
    Result,
};
use std::path::Path;

pub struct App;
impl Hooks for App {
    fn authentication() -> loco_rs::auth::Authentication {
        loco_rs::auth::Authentication::by::<crate::models::user::User>()
    }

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

    fn initializers(
        _ctx: &AppContext,
    ) -> impl std::future::Future<Output = Result<Vec<Box<dyn Initializer>>>> + Send {
        let initializer: Box<dyn Initializer> =
            Box::new(initializers::view_engine::ViewEngineInitializer);
        std::future::ready(Ok(vec![initializer]))
    }

    fn after_context(
        ctx: AppContext,
    ) -> impl std::future::Future<Output = Result<AppContext>> + Send {
        // Parse the `settings:` block once, so a typo in it fails boot rather
        // than the first request that reads it.
        std::future::ready(ctx.settings::<AppSettings>().map(|_| ctx))
    }

    fn routes(routes: &mut RouteSet) {
        routes::draw(routes);
    }

    fn jobs(jobs: &mut Jobs) {
        jobs.register::<DownloadJob>();
        jobs.register::<crate::jobs::password_reset_job::PasswordResetJob>();
    }

    #[allow(unused_variables)]
    fn models(models: &mut Models) {
        models.register::<crate::models::session::Session>();
        models.register::<crate::models::post::Post>();
        // models-inject (do not remove)
        models.register::<User>();
    }

    #[allow(unused_variables)]
    fn tasks(tasks: &mut Tasks) {
        // tasks-inject (do not remove)
        tasks.register(tasks::user_create::UserCreate);
        tasks.register(tasks::user_delete::UserDelete);
    }

    fn migrations() -> loco_rs::orm::migrate::Migrations {
        crate::migrations::all()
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

/// The program, which `src/bin/main.rs` runs. It is compiled here, with the app, so a change
/// to the app leaves only the binary to link.
#[must_use = "the program runs when it is awaited"]
pub fn main() -> cli::Main {
    Box::pin(cli::main::<App>())
}
