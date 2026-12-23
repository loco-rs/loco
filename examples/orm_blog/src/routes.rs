use loco_rs::prelude::*;

use crate::controllers;

/// Every route of the app. `cargo loco routes` lists them.
pub fn draw(routes: &mut RouteSet) {
    routes.scope("/api", |api| {
        api.post("/auth/register", controllers::auth::register);
        api.post("/auth/login", controllers::auth::login);
        api.delete("/auth/logout", controllers::auth::logout);
        api.get("/auth/current", controllers::auth::current);

        // One path, one parameter name: `show` reads it as a slug, the writes
        // as an id.
        api.resources(
            resources!(controllers::posts, except: [new, edit])
                .param("key")
                .member(|post| {
                    post.post("publish", controllers::posts::publish);
                }),
        );
        api.post("/posts/{id}/comments", controllers::comments::create);
        api.post("/comments/{id}/approve", controllers::comments::approve);

        api.get("/tags", controllers::tags::index);
        api.get("/tags/{slug}/posts", controllers::tags::posts);
        api.get("/authors/{id}/stats", controllers::authors::stats);
    });
}
