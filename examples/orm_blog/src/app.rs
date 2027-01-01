use std::path::Path;

use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::RouteSet,
    db,
    describe::Models,
    environment::Environment,
    jobs::Jobs,
    task::Tasks,
    Result,
};

use crate::{
    jobs::reading_time_job::ReadingTimeJob,
    migrations,
    models::{comment::Comment, post::Post, session::Session, tag::Tag, user::User},
    on_start, routes, tasks,
};

pub struct App;

impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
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

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        on_start::run(&ctx).await?;
        Ok(ctx)
    }

    fn routes(routes: &mut RouteSet) {
        routes::draw(routes);
    }

    fn jobs(jobs: &mut Jobs) {
        jobs.register::<ReadingTimeJob>();
    }

    fn tasks(tasks: &mut Tasks) {
        tasks.register(tasks::prune_drafts::PruneDrafts);
        tasks.register(tasks::reading_times::ReadingTimes);
        tasks.register(tasks::seed_blog::SeedBlog);
    }

    fn models(models: &mut Models) {
        models
            .register::<User>()
            .register::<Session>()
            .register::<Post>()
            .register::<Comment>()
            .register::<Tag>();
    }

    fn migrations() -> loco_rs::orm::migrate::Migrations {
        migrations::all()
    }

    async fn truncate(ctx: &AppContext) -> Result<()> {
        // Children first: the foreign keys point at the parents.
        db::truncate::<Comment>(&ctx.db).await?;
        db::truncate::<Post>(&ctx.db).await?;
        db::truncate::<Tag>(&ctx.db).await?;
        db::truncate::<Session>(&ctx.db).await?;
        db::truncate::<User>(&ctx.db).await?;
        Ok(())
    }

    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        tasks::seed_blog::seed(ctx, base).await
    }
}
