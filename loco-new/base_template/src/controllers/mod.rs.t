// A handler's errors are its responses.
#![allow(clippy::missing_errors_doc)]

{%- if settings.auth -%}
pub mod auth;
{%- else -%}
pub mod home;
{%- endif -%}
{%- if settings.asset and settings.asset.kind == "server" %}
pub mod page;
{%- endif -%}
