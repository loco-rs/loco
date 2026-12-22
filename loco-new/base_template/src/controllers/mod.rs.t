// A handler's errors are its responses.
#![allow(clippy::missing_errors_doc)]

{% if not settings.auth -%}
pub mod home;
{%- endif -%}
{%- if settings.asset and settings.asset.kind == "server" %}
pub mod page;
{%- endif -%}
{%- if settings.asset and settings.asset.kind == "inertia" %}
pub mod greetings;
{%- endif -%}
