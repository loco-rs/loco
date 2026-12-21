use loco_rs::app::{AppContext, Hooks};
use loco_rs::{controller::RouteSet, jobs::Jobs, orm::migrate::Migrations, task::Tasks}; // new

use crate::{jobs::notify_commenters_job::NotifyCommentersJob, migrations, routes, tasks::publish_post::PublishPost};

pub struct App;

impl Hooks for App {
    fn app_name() -> &'static str { env!("CARGO_CRATE_NAME") }

    fn routes(routes: &mut RouteSet) { routes::draw(routes) } // new

    fn jobs(jobs: &mut Jobs) { // new
        jobs.register::<NotifyCommentersJob>(); // new
    }

    fn tasks(tasks: &mut Tasks) { // new
        tasks.register(PublishPost);
    }

    fn migrations() -> Migrations { migrations::all() }
}
