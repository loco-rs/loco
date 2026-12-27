# Deployment with Kamal (https://kamal-deploy.org): `kamal setup` once, then
# `kamal deploy`. Change the server, image and host names to yours.
service: {{settings.package_name}}
image: your-user/{{settings.package_name}}

servers:
  web:
    hosts:
      - 192.168.0.1
    options:
      # Seconds until Docker kills the container. Without it that is 10, less
      # than the `shutdown_timeout` of config/production.yaml.
      stop-timeout: 30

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
  # The values come from .kamal/secrets. An app that uses `cargo loco
  # credentials` also lists LOCO_MASTER_KEY here and there.
{%- if settings.db %}
  secret:
{%- if settings.auth %}
    - JWT_SECRET
{%- endif %}
{%- if settings.auth or settings.asset and settings.asset.kind == "inertia" %}
    - SESSION_SECRET
{%- endif %}
{%- if settings.db.kind == "pg" %}
    - DATABASE_URL
{%- endif %}
{%- if settings.background and settings.background.queue_kind == "Redis" %}
    - REDIS_URL
{%- elif settings.background and settings.background.queue_kind == "Postgres" and settings.db.kind != "pg" %}
    - QUEUE_URL
{%- endif %}
{%- if settings.mailer %}
    - MAILER_HOST
    - MAILER_USER
    - MAILER_PASSWORD
{%- endif %}
{%- elif settings.asset and settings.asset.kind == "inertia" %}
  secret:
    - SESSION_SECRET
{%- if settings.background and settings.background.queue_kind == "Redis" %}
    - REDIS_URL
{%- elif settings.background and settings.background.queue_kind == "Postgres" %}
    - QUEUE_URL
{%- endif %}
{%- elif settings.background and settings.background.queue_kind == "Redis" %}
  secret:
    - REDIS_URL
{%- elif settings.background and settings.background.queue_kind == "Postgres" %}
  secret:
    - QUEUE_URL
{%- endif %}
{%- set sqlite_file = false %}
{%- if settings.db and settings.db.kind == "sqlite" %}{% set sqlite_file = true %}{% endif %}
{%- if settings.background and settings.background.queue_kind == "Sqlite" %}{% set sqlite_file = true %}{% endif %}
{%- if sqlite_file %}

# SQLite files outlive the container.
volumes:
  - "{{settings.package_name}}_storage:/app/storage"
{%- endif %}

builder:
  arch: amd64
