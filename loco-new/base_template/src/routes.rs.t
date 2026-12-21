use loco_rs::prelude::*;

use crate::controllers;

/// Every route of the app. `cargo loco routes` lists them.
pub fn draw(routes: &mut RouteSet) {
    {%- if settings.asset and settings.asset.kind == "server" %}
    routes.root(controllers::page::index);
    {%- endif %}
    {%- if settings.auth %}
    routes.scope("/api/auth", |auth| {
        auth.post("/register", controllers::auth::register);
        auth.get("/verify/{token}", controllers::auth::verify);
        auth.post("/login", controllers::auth::login);
        auth.post("/forgot", controllers::auth::forgot);
        auth.post("/reset", controllers::auth::reset);
        auth.get("/current", controllers::auth::current);
        auth.post("/magic-link", controllers::auth::magic_link);
        auth.get("/magic-link/{token}", controllers::auth::magic_link_verify);
        auth.post(
            "/resend-verification-mail",
            controllers::auth::resend_verification_email,
        );
    });
    {%- else %}
    routes.get("/api", controllers::home::current);
    {%- endif %}
}
