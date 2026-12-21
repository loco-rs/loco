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
    {%- if not settings.auth %}
    routes.get("/api", controllers::home::current);
    {%- endif %}
}
