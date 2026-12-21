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
    {%- if settings.background %}
    bgworker::{BackgroundWorker, Queue},
    {%- endif %}
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    {%- if settings.auth %}
    db,
    {%- endif %}
    environment::Environment,
    task::Tasks,
    Result,
};
#[allow(unused_imports)]
use crate::{
    controllers ,tasks
    {%- if settings.initializers -%}
    , initializers
    {%- endif %} 
    {%- if settings.auth %}
    , models::user::User
    {%- endif %}
    {%- if settings.background %}
    , workers::downloader::DownloadWorker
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
        // Parse the `settings:` block once, so a typo in it fails boot rather
        // than the first request that reads it.
        std::future::ready(ctx.settings::<AppSettings>().map(|_| ctx))
    }

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes() // controller routes below
        {%- if not settings.auth %}
            .add_route(controllers::home::routes())
            {%- if settings.asset and settings.asset.kind == "server" %}
            .add_route(controllers::page::routes())
            {%- endif %}
        {%- elif settings.asset and settings.asset.kind == "server" %}
            .allow_unauthenticated(|routes| routes.add_route(controllers::page::routes()))
        {%- endif %}
    }

    {%- if settings.background %}

    async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
        queue.register(DownloadWorker::build(ctx)).await?;
        Ok(())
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
        db::seed::<User>(&ctx.db, &base.join("users.yaml")).await?;
        Ok(())
    }
    {%- endif %}
    {%- endif %}
}
