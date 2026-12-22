# Copy to `.env` for local runs: `cp .env.example .env`.
#
# Loco reads `.env`, `.env.<env>` and `.env.<env>.local` at boot in every
# environment except production (later files win; the real environment always
# wins). Production reads only the real environment, unless LOCO_DOTENV=1.
# `.env` and `.env.*.local` are gitignored: never commit real secrets.
#
# The variables below are the ones `config/production.yaml` requires (a
# `get_env` with no `default=`). A missing one fails boot, and every missing
# one is listed in the same error.
#
# They are commented out because a value set here, even an empty one, beats
# the `default=` the development config gives the same variable. Uncomment
# the ones you want to set locally.

# The public host mailers and links point to, e.g. https://example.com
# HOST=

# The address users write to for help; production.yaml requires it.
# SUPPORT_EMAIL=
{%- if settings.db %}

# Database connection URI.
# DATABASE_URL=
{%- endif %}
{%- if settings.auth %}

# Secret for signing JWTs. Generate one with `openssl rand -base64 64`.
# JWT_SECRET=

# Secret for signing cookies and password reset links. Generate one the same way.
# SESSION_SECRET=
{%- elif settings.asset and settings.asset.kind == "inertia" %}

# Secret for signing cookies. Generate one with `openssl rand -base64 64`.
# SESSION_SECRET=
{%- endif %}
{%- if settings.background %}
{%- if settings.background.mode == "BackgroundQueue" %}
{%- if settings.background.queue_kind == "Redis" %}

# Redis connection URI for the background queue.
# REDIS_URL=
{%- elif settings.background.queue_kind == "Postgres" %}
{%- if settings.db and settings.db.kind == "pg" %}{% else %}

# Connection URI for the background queue.
# QUEUE_URL=
{%- endif %}
{%- elif settings.background.queue_kind == "Sqlite" %}
{%- if settings.db and settings.db.kind == "sqlite" %}{% else %}

# Connection URI for the background queue.
# QUEUE_URL=
{%- endif %}
{%- endif %}
{%- endif %}
{%- endif %}
{%- if settings.mailer %}

# SMTP delivery.
# MAILER_HOST=
# MAILER_USER=
# MAILER_PASSWORD=
{%- endif %}
