# Deployment with Kamal (https://kamal-deploy.org): `kamal setup` once, then
# `kamal deploy`. Change the server, image and host names to yours.
service: {{settings.package_name}}
image: your-user/{{settings.package_name}}

servers:
  web:
    - 192.168.0.1

proxy:
  ssl: true
  host: app.example.com
  app_port: 5150
  healthcheck:
    path: /up

registry:
  username: your-user
  # The value comes from .kamal/secrets.
  password:
    - KAMAL_REGISTRY_PASSWORD

env:
  clear:
    HOST: https://app.example.com
    SUPPORT_EMAIL: support@example.com
  secret:
    - KAMAL_REGISTRY_PASSWORD
{%- if settings.auth %}
    - JWT_SECRET
{%- endif %}
{%- if settings.db and settings.db.kind == "pg" %}
    - DATABASE_URL
{%- endif %}
{%- if settings.background and settings.background.queue_kind == "Redis" %}
    - REDIS_URL
{%- elif settings.background and settings.background.queue_kind == "Postgres" %}
{%- if settings.db and settings.db.kind == "pg" %}{% else %}
    - QUEUE_URL
{%- endif %}
{%- endif %}
{%- if settings.mailer %}
    - MAILER_HOST
    - MAILER_USER
    - MAILER_PASSWORD
{%- endif %}
{%- if settings.db and settings.db.kind == "sqlite" %}

# The SQLite database outlives the container.
volumes:
  - "{{settings.package_name}}_storage:/app/storage"
{%- endif %}

builder:
  arch: amd64
