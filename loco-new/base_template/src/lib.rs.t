pub mod app;
pub mod controllers;
pub mod initializers;
pub mod data;
{%- if settings.db %}
pub mod dtos;
{%- endif %}
{%- if settings.mailer %}
pub mod mailers;
{%- endif %}
{%- if settings.db %}
pub mod migrations;
pub mod models;
{%- endif %}
pub mod settings;
pub mod tasks;
pub mod views;
{%- if settings.background %}
pub mod workers;
{%- endif %}
