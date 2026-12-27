use async_trait::async_trait;
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    bgworker::Queue,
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
            .add_route(controllers::posts::routes())
            .add_route(controllers::comments::routes())
    }

    async fn connect_workers(_ctx: &AppContext, _queue: &Queue) -> Result<()> {
        Ok(())
    }

    fn register_tasks(_tasks: &mut Tasks) {}

    async fn seed(_ctx: &AppContext, _base: &std::path::Path) -> Result<()> {
        Ok(())
    }

    fn migrations() -> loco_rs::orm::migrate::Migrations {
        migrations::all()
    }

    async fn truncate(ctx: &AppContext) -> Result<()> {
        db::truncate::<Comment>(&ctx.db).await?;
        db::truncate::<Post>(&ctx.db).await?;
        db::truncate::<Tag>(&ctx.db).await?;
        db::truncate::<User>(&ctx.db).await?;
        Ok(())
    }
}
