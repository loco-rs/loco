use crate::settings::AppSettings;
#[allow(unused_imports)]
use crate::{jobs::download_job::DownloadJob, routes, tasks};
use loco_rs::{
    app::{AppContext, Hooks},
    boot::{create_app, BootResult, StartMode},
    cli,
    config::Config,
    controller::RouteSet,
    environment::Environment,
    jobs::Jobs,
    task::Tasks,
    Result,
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
    }

    #[allow(unused_variables)]
    fn tasks(tasks: &mut Tasks) {
        // tasks-inject (do not remove)
    }
}

/// The program, which `src/bin/main.rs` runs. It is compiled here, with the app, so a change
/// to the app leaves only the binary to link.
#[must_use = "the program runs when it is awaited"]
pub fn main() -> cli::Main {
    Box::pin(cli::main::<App>())
}
