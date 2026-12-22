{%- if not settings.auth -%}
mod home;
{%- endif -%}
{%- if settings.asset and settings.asset.kind == "server" %}
mod page;
{%- endif -%}
{%- if settings.asset and settings.asset.kind == "inertia" %}
mod greetings;
{%- endif -%}
