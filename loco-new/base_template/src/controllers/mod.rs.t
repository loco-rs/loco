{%- if not settings.auth -%}
pub mod home;
{%- endif -%}
{%- if settings.asset and settings.asset.kind == "server" %}
pub mod page;
{%- endif -%}
