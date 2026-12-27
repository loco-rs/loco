{%- if settings.auth -%}
use std::path::Path;
{% endif -%}
use loco_rs::{
    app::{
        AppContext, Hooks,
        {%- if settings.initializers.view_engine %}
        Initializer,
        {%- endif %}
    },
    boot::{create_app, BootResult, StartMode},
    cli,
    config::Config,
    {%- if settings.asset and settings.asset.kind == "inertia" %}
    controller::{inertia::InertiaConfig, RouteSet},
    {%- else %}
    controller::RouteSet,
    {%- endif %}
    {%- if settings.auth %}
    db,
    {%- endif %}
    {%- if settings.db %}
    describe::Models,
    {%- endif %}
    environment::Environment,
    {%- if settings.background %}
    jobs::Jobs,
    {%- endif %}
    task::Tasks,
    Result,
};
#[allow(unused_imports)]
use crate::{
    routes, tasks
    {%- if settings.initializers -%}
    , initializers
    {%- endif %} 
    {%- if settings.auth %}
    , models::user::User
    {%- endif %}
    {%- if settings.background %}
    , jobs::download_job::DownloadJob
    {%- endif %}
};
use crate::settings::AppSettings;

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

    async fn boot(mode: StartMode, environment: &Environment, config: Config) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    {%- if settings.initializers.view_engine %}

    fn initializers(
        _ctx: &AppContext,
    ) -> impl std::future::Future<Output = Result<Vec<Box<dyn Initializer>>>> + Send {
        let initializer: Box<dyn Initializer> =
            Box::new(initializers::view_engine::ViewEngineInitializer);
        std::future::ready(Ok(vec![initializer]))
    }
    {%- endif %}

    fn after_context(
        ctx: AppContext,
    ) -> impl std::future::Future<Output = Result<AppContext>> + Send {
        {%- if settings.asset and settings.asset.kind == "inertia" %}
        // The page every browser visit gets, from the frontend build. Chain
        // `.share(key, value)` for a prop every page carries.
        ctx.shared_store
            .insert(InertiaConfig::from_file("frontend/dist/index.html"));
        {%- endif %}
        // Parse the `settings:` block once, so a typo in it fails boot rather
        // than the first request that reads it.
        std::future::ready(ctx.settings::<AppSettings>().map(|_| ctx))
    }

    fn routes(routes: &mut RouteSet) {
        routes::draw(routes);
    }

    {%- if settings.background %}

    fn jobs(jobs: &mut Jobs) {
        jobs.register::<DownloadJob>();
    }
    {%- endif %}

    {%- if settings.db %}

    #[allow(unused_variables)]
    fn models(models: &mut Models) {
        // models-inject (do not remove)
        {%- if settings.auth %}
        models.register::<User>();
        {%- endif %}
    }
    {%- endif %}

    #[allow(unused_variables)]
    fn tasks(tasks: &mut Tasks) {
        // tasks-inject (do not remove)
        {%- if settings.auth %}
        tasks.register(tasks::user_create::UserCreate);
        tasks.register(tasks::user_delete::UserDelete);
        {%- endif %} 
    }

    {%- if settings.db %}

    fn migrations() -> loco_rs::orm::migrate::Migrations {
        crate::migrations::all()
    }

    {%- if settings.auth %}
    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        // Sample users, whose password anyone can read in `db/seeds`.
        if ctx.environment == Environment::Production {
            tracing::warn!("the sample data of db/seeds is not loaded in production");
            return Ok(());
        }
        db::seed::<User>(&ctx.db, &base.join("users.yaml")).await?;
        Ok(())
    }
    {%- endif %}
    {%- endif %}
}

/// The program, which `src/bin/main.rs` runs. It is compiled here, with the app, so a change
/// to the app leaves only the binary to link.
#[must_use = "the program runs when it is awaited"]
pub fn main() -> cli::Main {
    Box::pin(cli::main::<App>())
}
