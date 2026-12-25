//! An app as a value.
//!
//! [`Hooks`] has no `self`, so code that takes an app takes it as a type, and the
//! compiler builds that code again in every app, on every rebuild. The framework
//! passes the app as an [`AnyApp`] instead: starting an app and running its commands
//! are compiled once, here, and an app compiles only its own hooks.
//!
//! A function an app names must not name a future of the framework's either: a body
//! of an `async fn` is built where it is used. It returns a [`BoxFuture`] instead.

use std::marker::PhantomData;
#[cfg(loco_db)]
use std::path::Path;

use axum::Router as AxumRouter;
use futures_util::future::BoxFuture;
#[cfg(loco_db)]
use loco_orm::migrate::{Migrations, Schema};

use super::{AppContext, Hooks, Initializer};
#[cfg(feature = "auth")]
use crate::auth::Authentication;
use crate::{
    boot::ServeParams,
    config::Config,
    controller::{middleware::MiddlewareStack, RouteSet},
    describe::Models,
    environment::Environment,
    jobs::Jobs,
    logger::BoxedLayer,
    task::Tasks,
    Result,
};

/// Any app: its hooks, without its type.
pub type AnyApp = &'static dyn AnyHooks;

/// The hooks of `H`.
pub fn hooks_of<H: Hooks + ?Sized>() -> AnyApp {
    &Of::<H>(PhantomData)
}

struct Of<H: ?Sized>(PhantomData<fn() -> H>);

/// [`Hooks`] with every method on a value and every future boxed.
#[cfg_attr(not(feature = "cli"), allow(dead_code))]
pub trait AnyHooks: Send + Sync {
    /// The path of the app's type.
    #[cfg(feature = "console")]
    fn type_name(&self) -> &'static str;

    fn app_version(&self) -> String;

    fn app_name(&self) -> &'static str;

    fn serve<'a>(
        &self,
        app: AxumRouter,
        ctx: &'a AppContext,
        params: &'a ServeParams,
    ) -> BoxFuture<'a, Result<()>>;

    fn init_logger(&self, ctx: &AppContext) -> Result<bool>;

    fn log_layers(&self, ctx: &AppContext) -> Result<Vec<BoxedLayer>>;

    fn load_config<'a>(&self, environment: &'a Environment) -> BoxFuture<'a, Result<Config>>;

    fn before_routes<'a>(
        &self,
        ctx: &'a AppContext,
    ) -> BoxFuture<'a, Result<AxumRouter<AppContext>>>;

    fn after_routes<'a>(
        &self,
        router: AxumRouter,
        ctx: &'a AppContext,
    ) -> BoxFuture<'a, Result<AxumRouter>>;

    fn initializers<'a>(
        &self,
        ctx: &'a AppContext,
    ) -> BoxFuture<'a, Result<Vec<Box<dyn Initializer>>>>;

    fn before_run<'a>(&self, ctx: &'a AppContext) -> BoxFuture<'a, Result<()>>;
    #[cfg(feature = "auth")]
    fn authentication(&self) -> Authentication;

    fn routes(&self, routes: &mut RouteSet);

    fn after_context(&self, ctx: AppContext) -> BoxFuture<'static, Result<AppContext>>;

    fn tasks(&self, tasks: &mut Tasks);

    fn jobs(&self, jobs: &mut Jobs);

    fn models(&self, models: &mut Models);

    fn middleware(&self, stack: &mut MiddlewareStack);
    #[cfg(loco_db)]
    fn migrations(&self) -> Migrations;
    #[cfg(loco_db)]
    fn schema(&self) -> Option<fn(&mut Schema)>;
    #[cfg(loco_db)]
    fn truncate<'a>(&self, ctx: &'a AppContext) -> BoxFuture<'a, Result<()>>;
    #[cfg(loco_db)]
    fn seed<'a>(&self, ctx: &'a AppContext, path: &'a Path) -> BoxFuture<'a, Result<()>>;
    #[cfg(loco_db)]
    fn dump<'a>(&self, ctx: &'a AppContext, base: &'a Path) -> BoxFuture<'a, Result<()>>;

    fn on_shutdown<'a>(&self, ctx: &'a AppContext) -> BoxFuture<'a, ()>;
}

impl<H: Hooks + ?Sized> AnyHooks for Of<H> {
    #[cfg(feature = "console")]
    fn type_name(&self) -> &'static str {
        std::any::type_name::<H>()
    }

    fn app_version(&self) -> String {
        H::app_version()
    }

    fn app_name(&self) -> &'static str {
        H::app_name()
    }

    fn serve<'a>(
        &self,
        app: AxumRouter,
        ctx: &'a AppContext,
        params: &'a ServeParams,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(H::serve(app, ctx, params))
    }

    fn init_logger(&self, ctx: &AppContext) -> Result<bool> {
        H::init_logger(ctx)
    }

    fn log_layers(&self, ctx: &AppContext) -> Result<Vec<BoxedLayer>> {
        H::log_layers(ctx)
    }

    fn load_config<'a>(&self, environment: &'a Environment) -> BoxFuture<'a, Result<Config>> {
        Box::pin(H::load_config(environment))
    }

    fn before_routes<'a>(
        &self,
        ctx: &'a AppContext,
    ) -> BoxFuture<'a, Result<AxumRouter<AppContext>>> {
        Box::pin(H::before_routes(ctx))
    }

    fn after_routes<'a>(
        &self,
        router: AxumRouter,
        ctx: &'a AppContext,
    ) -> BoxFuture<'a, Result<AxumRouter>> {
        Box::pin(H::after_routes(router, ctx))
    }

    fn initializers<'a>(
        &self,
        ctx: &'a AppContext,
    ) -> BoxFuture<'a, Result<Vec<Box<dyn Initializer>>>> {
        Box::pin(H::initializers(ctx))
    }

    fn before_run<'a>(&self, ctx: &'a AppContext) -> BoxFuture<'a, Result<()>> {
        Box::pin(H::before_run(ctx))
    }

    #[cfg(feature = "auth")]
    fn authentication(&self) -> Authentication {
        H::authentication()
    }

    fn routes(&self, routes: &mut RouteSet) {
        H::routes(routes);
    }

    fn after_context(&self, ctx: AppContext) -> BoxFuture<'static, Result<AppContext>> {
        Box::pin(H::after_context(ctx))
    }

    fn tasks(&self, tasks: &mut Tasks) {
        H::tasks(tasks);
    }

    fn jobs(&self, jobs: &mut Jobs) {
        H::jobs(jobs);
    }

    fn models(&self, models: &mut Models) {
        H::models(models);
    }

    fn middleware(&self, stack: &mut MiddlewareStack) {
        H::middleware(stack);
    }

    #[cfg(loco_db)]
    fn migrations(&self) -> Migrations {
        H::migrations()
    }

    #[cfg(loco_db)]
    fn schema(&self) -> Option<fn(&mut Schema)> {
        H::schema()
    }

    #[cfg(loco_db)]
    fn truncate<'a>(&self, ctx: &'a AppContext) -> BoxFuture<'a, Result<()>> {
        Box::pin(H::truncate(ctx))
    }

    #[cfg(loco_db)]
    fn seed<'a>(&self, ctx: &'a AppContext, path: &'a Path) -> BoxFuture<'a, Result<()>> {
        Box::pin(H::seed(ctx, path))
    }

    #[cfg(loco_db)]
    fn dump<'a>(&self, ctx: &'a AppContext, base: &'a Path) -> BoxFuture<'a, Result<()>> {
        Box::pin(H::dump(ctx, base))
    }

    fn on_shutdown<'a>(&self, ctx: &'a AppContext) -> BoxFuture<'a, ()> {
        Box::pin(H::on_shutdown(ctx))
    }
}
