use loco_rs::app::Hooks;
use loco_rs::{
    controller::RouteSet, describe::Models, jobs::Jobs, orm::migrate::Migrations, task::Tasks,
}; // new

use crate::{
    jobs::notify_commenters_job::NotifyCommentersJob,
    migrations,
    models::{comment::Comment, post::Post, user::User},
    routes,
    tasks::publish_post::PublishPost,
};

pub struct App;

impl Hooks for App {
    fn app_name() -> &'static str {
        env!("CARGO_CRATE_NAME")
    }

    fn routes(routes: &mut RouteSet) {
        routes::draw(routes)
    } // new

    fn jobs(jobs: &mut Jobs) {
        // new
        jobs.register::<NotifyCommentersJob>(); // new
    }

    fn models(models: &mut Models) {
        // new: what `cargo loco console` and `describe` see
        models
            .register::<User>()
            .register::<Post>()
            .register::<Comment>();
    }

    fn tasks(tasks: &mut Tasks) {
        // new
        tasks.register(PublishPost);
    }

    fn migrations() -> Migrations {
        migrations::all()
    }
}
