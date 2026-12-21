use std::path::Path;

use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{BackgroundWorker, Queue},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    db,
    describe::Models,
    environment::Environment,
    task::Tasks,
    Result,
};

use crate::{
    controllers, migrations,
    models::{comments::Comment, posts::Post, tags::Tag, users::User},
    tasks,
    workers::reading_time::ReadingTimeWorker,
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

    fn routes(_ctx: &AppContext) -> AppRoutes {
        AppRoutes::with_default_routes()
            .add_route(controllers::auth::routes())
            .add_route(controllers::posts::routes())
            .add_route(controllers::comments::routes())
            .add_route(controllers::tags::routes())
            .add_route(controllers::authors::routes())
    }

    async fn connect_workers(ctx: &AppContext, queue: &Queue) -> Result<()> {
        queue.register(ReadingTimeWorker::build(ctx)).await?;
        Ok(())
    }

    fn tasks(tasks: &mut Tasks) {
        tasks.register(tasks::prune_drafts::PruneDrafts);
        tasks.register(tasks::seed_blog::SeedBlog);
    }

    fn models(models: &mut Models) {
        models
            .register::<User>()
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
        db::truncate::<User>(&ctx.db).await?;
        Ok(())
    }

    async fn seed(ctx: &AppContext, base: &Path) -> Result<()> {
        tasks::seed_blog::seed(ctx, base).await
    }
}
