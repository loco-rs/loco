{%- if settings.db -%}
pub mod common;
{% endif -%}
{%- if not settings.auth -%}
pub mod home;
{%- endif -%}
