use loco_rs::prelude::*;

use crate::controllers;

/// Every route of the app. `cargo loco routes` lists them.
pub fn draw(routes: &mut RouteSet) {
    routes.scope("/api/pages", |api| {
        api.get("/", controllers::pages::index);
        api.get("/home", controllers::pages::home);
        api.get("/about", controllers::pages::about);
    });
    routes.root(controllers::home::current);
    routes.get("/api", controllers::home::current);
}
