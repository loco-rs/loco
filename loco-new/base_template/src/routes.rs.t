use loco_rs::prelude::*;

use crate::controllers;

/// Every route of the app. `cargo loco routes` lists them.
pub fn draw(routes: &mut RouteSet) {
    {%- if settings.asset and settings.asset.kind == "server" %}
    {%- if settings.auth %}
    routes.allow_unauthenticated(|routes| {
        routes.root(controllers::page::index);
    });
    {%- else %}
    routes.root(controllers::page::index);
    {%- endif %}
    {%- endif %}
    {%- if settings.asset and settings.asset.kind == "inertia" %}
    {%- if settings.auth %}
    routes.allow_unauthenticated(|routes| {
        routes.root(controllers::greetings::index);
        routes.post("/greetings", controllers::greetings::create);
    });
    {%- else %}
    routes.root(controllers::greetings::index);
    routes.post("/greetings", controllers::greetings::create);
    {%- endif %}
    {%- endif %}
    {%- if not settings.asset %}
    {%- if settings.auth %}
    routes.allow_unauthenticated(|routes| {
        routes.root(controllers::home::current);
    });
    {%- else %}
    routes.root(controllers::home::current);
    {%- endif %}
    {%- endif %}
    {%- if not settings.auth %}
    routes.get("/api", controllers::home::current);
    {%- endif %}
}
