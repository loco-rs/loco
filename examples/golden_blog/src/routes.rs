use loco_rs::prelude::*;

use crate::controllers::{api, posts};

pub fn draw(routes: &mut RouteSet) {
    // new
    routes.resources(resources!(posts, only: [show])); // new
    routes.namespace("api", |api| {
        api.resources(resources!(api::posts, except: [new, edit]))
    }); // new
}
