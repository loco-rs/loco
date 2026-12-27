use loco_rs::prelude::*;

use crate::controllers;

/// Every route of the app. `cargo loco routes` lists them.
pub fn draw(routes: &mut RouteSet) {
    routes.namespace("api", |api| {
        api.resources(resources!(controllers::posts, except: [new, edit]));
    });
    routes.layer(RequireAuthentication);
    routes.allow_unauthenticated(|routes| {
        routes.scope("/api", |routes| {
            let period = std::time::Duration::from_mins(3);
            routes
                .post("/session", controllers::sessions::create)
                .rate_limit(10, period);
            routes.resource(
                resource!(controllers::sessions, only: [show, destroy])
                    .name("session")
                    .path("session"),
            );
            routes
                .post("/passwords", controllers::passwords::create)
                .rate_limit(10, period);
            routes.resources(resources!(controllers::passwords, only: [update]).param("token"));
        });
    });
    routes.allow_unauthenticated(|routes| {
        routes.root(controllers::home::current);
    });
}
