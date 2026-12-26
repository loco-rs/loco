{%- if settings.db -%}
pub mod common;
{% endif -%}
{%- if not settings.auth or not settings.asset -%}
pub mod home;
{%- endif -%}
