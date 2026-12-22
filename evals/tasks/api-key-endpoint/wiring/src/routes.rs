use loco_rs::prelude::*;

use crate::controllers;

/// Every route of the app. `cargo loco routes` lists them.
pub fn draw(routes: &mut RouteSet) {
    routes.layer(RequireAuthentication);
    routes.allow_unauthenticated(|routes| {
        let period = std::time::Duration::from_secs(180);
        routes
            .post("/session", controllers::sessions::create)
            .rate_limit(10, period);
        routes.resource(
            resource!(controllers::sessions, only: [new, destroy])
                .name("session")
                .path("session"),
        );
        routes
            .post("/passwords", controllers::passwords::create)
            .rate_limit(10, period);
        routes.resources(
            resources!(controllers::passwords, only: [new, edit, update]).param("token"),
        );
    });
    routes.allow_unauthenticated(|routes| {
        routes.root(controllers::page::index);
        // The API key is checked by the handler's extractor.
        routes.get("/api/machine/whoami", controllers::machine::whoami);
    });
}
