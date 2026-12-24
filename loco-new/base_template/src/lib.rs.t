pub mod app;
pub mod controllers;
{%- if settings.auth and settings.asset and settings.asset.kind == "inertia" %}
pub mod inertia;
{%- endif %}
pub mod initializers;
pub mod data;
{%- if settings.mailer %}
pub mod mailers;
{%- endif %}
{%- if settings.db %}
pub mod migrations;
pub mod models;
{%- endif %}
pub mod routes;
pub mod settings;
pub mod tasks;
pub mod views;
{%- if settings.background %}
pub mod jobs;
{%- endif %}
