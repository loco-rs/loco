//! What an app compiles to start, to run its commands and to queue its jobs.
#![cfg(all(loco_db, feature = "cli"))]

use std::{
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use loco_rs::{app::Hooks, cli, controller::RouteSet, prelude::*, testing::app::TestApp};

struct CountedApp;

impl Hooks for CountedApp {
    fn app_name() -> &'static str {
        "counted"
    }

    fn routes(_routes: &mut RouteSet) {}
}

/// The framework starts an app and runs its commands with code of its own: only
/// the hooks, and the way to them, are built for the app's type.
#[test]
fn an_app_adds_few_functions_to_the_framework() {
    drop(Box::pin(cli::main::<CountedApp>()) as cli::Main);

    let count = functions_naming("CountedApp");
    assert!((1..=100).contains(&count), "{count} functions");
}

struct CountedJob;

impl Job for CountedJob {
    type Args = Json<u32>;

    async fn perform(_ctx: &AppContext, _args: Self::Args) -> Result<()> {
        Ok(())
    }
}

fn queue(ctx: AppContext) -> Pin<Box<dyn Future<Output = Result<String>> + Send>> {
    Box::pin(async move { CountedJob::perform_later(&ctx, &Json(1)).await })
}

/// How a job is queued, run and retried is compiled in the framework: the app
/// builds what reads the job's arguments and performs it.
#[test]
fn a_job_adds_few_functions_to_the_framework() {
    let mut jobs = Jobs::new();
    jobs.register::<CountedJob>();
    std::hint::black_box(queue as fn(_) -> _);

    let count = functions_naming("CountedJob");
    assert!((1..=60).contains(&count), "{count} functions");
}

struct CountedTask;

impl Future for CountedTask {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        Poll::Ready(())
    }
}

/// The scopes a spawned task runs in are compiled in the framework.
#[test]
fn spawn_adds_few_functions_to_the_framework() {
    std::hint::black_box(loco_rs::spawn::<CountedTask> as fn(_) -> _);

    let count = functions_naming("CountedTask");
    assert!((1..=60).contains(&count), "{count} functions");
}

struct CountedBody;

impl Future for CountedBody {
    type Output = ();

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<()> {
        Poll::Ready(())
    }
}

fn scope(app: &TestApp) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
    Box::pin(app.scope(CountedBody))
}

/// The scopes a test's body runs in are compiled in the framework, once for all tests.
#[test]
fn a_test_body_adds_few_functions_to_the_framework() {
    std::hint::black_box(scope as fn(_) -> _);

    let count = functions_naming("CountedBody");
    assert!((1..=40).contains(&count), "{count} functions");
}

async fn counted_handler(State(_ctx): State<AppContext>) -> Result<Response> {
    format::json(1)
}

fn draw(routes: &mut RouteSet) {
    routes.get("/counted", counted_handler);
}

/// What serves a route is compiled in the framework: the app builds what calls its handler.
#[test]
fn a_handler_adds_few_functions_to_the_framework() {
    std::hint::black_box(draw as fn(&mut RouteSet));

    let count = functions_naming("counted_handler");
    assert!((1..=25).contains(&count), "{count} functions");
}

/// The functions of this program whose names have `marker` in them.
fn functions_naming(marker: &str) -> usize {
    let program = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    program
        .split(|byte| *byte == 0)
        .filter_map(|name| std::str::from_utf8(name).ok())
        .filter(|name| name.starts_with("_ZN") || name.starts_with("_R"))
        .filter(|name| name.contains(marker))
        .count()
}
