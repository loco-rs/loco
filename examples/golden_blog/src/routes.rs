use loco_rs::prelude::*;

use crate::controllers::{api, posts};

pub fn draw(routes: &mut RouteSet) {
    routes.resources(resources!(posts, only: [show]));
    routes.namespace("api", |api| {
        api.resources(resources!(api::posts, except: [new, edit]));
        api.resource(resource!(api::sessions, only: [create, destroy]).path("session"));
    });
}
