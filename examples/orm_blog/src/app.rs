use std::path::Path;

use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::{BackgroundWorker, Queue},
    boot::{create_app, BootResult, StartMode},
    config::Config,
    controller::AppRoutes,
    db,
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

#[async_trait]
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

    fn register_tasks(tasks: &mut Tasks) {
        tasks.register(tasks::prune_drafts::PruneDrafts);
        tasks.register(tasks::seed_blog::SeedBlog);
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
