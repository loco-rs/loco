# Read by `kamal` for the secrets config/deploy.yml names. Take each from your
# environment or a password manager; never write a secret into this file.
KAMAL_REGISTRY_PASSWORD=$KAMAL_REGISTRY_PASSWORD
{%- if settings.auth %}
JWT_SECRET=$JWT_SECRET
{%- endif %}
{%- if settings.auth or settings.asset and settings.asset.kind == "inertia" %}
SESSION_SECRET=$SESSION_SECRET
{%- endif %}
{%- if settings.db and settings.db.kind == "pg" %}
DATABASE_URL=$DATABASE_URL
{%- endif %}
{%- if settings.background and settings.background.queue_kind == "Redis" %}
REDIS_URL=$REDIS_URL
{%- elif settings.background and settings.background.queue_kind == "Postgres" %}
{%- if settings.db and settings.db.kind == "pg" %}{% else %}
QUEUE_URL=$QUEUE_URL
{%- endif %}
{%- endif %}
{%- if settings.mailer %}
MAILER_HOST=$MAILER_HOST
MAILER_USER=$MAILER_USER
MAILER_PASSWORD=$MAILER_PASSWORD
{%- endif %}
