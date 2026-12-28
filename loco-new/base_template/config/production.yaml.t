{%- set sql_queue = settings.background and settings.background.queue_kind in ["Postgres", "Sqlite"] -%}
# Loco configuration file documentation
#
# This is the production environment. It differs from development in one
# deliberate way: anything that is a secret or an address takes no default.
# `get_env(name="X")` with no `default` fails at startup if `X` is unset, which
# is what you want — a production app that silently falls back to a development
# secret or a localhost database is worse than one that refuses to boot.
#
# The variables this file requires:
#   DATABASE_URL, JWT_SECRET, SESSION_SECRET, HOST, SUPPORT_EMAIL, and the
#   MAILER_* / QUEUE_URL / REDIS_URL set below,
#   depending on which features you generated.

# Application logging configuration
logger:
  # Enable or disable logging.
  enable: true
  # Enable pretty backtrace (as RUST_BACKTRACE=1). Off in production: it
  # costs performance and puts source paths into your logs.
  pretty_backtrace: false
  # Log level, options: trace, debug, info, warn or error.
  level: <%= get_env(name="LOG_LEVEL", default=get_env(name="RAILS_LOG_LEVEL", default="info")) %>
  # Define the logging format. options: compact, pretty or json
  # `json` is the machine-readable one, for a log aggregator.
  format: json
  # By default the logger has filtering only logs that came from your code or logs that came from `loco` framework. to see all third party libraries
  # Uncomment the line below to override to see all third party libraries you can enable this config and override the logger filters.
  # override_filter: trace

# How long requests and jobs in progress may take to finish after a shutdown
# signal, in milliseconds. Keep it below the time your platform waits before it
# kills the process, often 30 seconds.
shutdown_timeout: 25000

# Web server configuration
server:
  # Port on which the server will listen. the server binding is 0.0.0.0:{PORT}
  port: <%= get_env(name="PORT", default="5150") %>
  # Binding for the server (which interface to bind to).
  # `0.0.0.0`, not `localhost`: inside a container or a VM, a server bound to
  # loopback is unreachable from outside it.
  binding: <%= get_env(name="BINDING", default="0.0.0.0") %>
  # The address people open the app at, with its scheme: https://example.com.
  # Required: links in outgoing mail start with it.
  host: <%= get_env(name="HOST") %>
  # The hosts this app answers for; any other gets a 403. Without a list it is
  # the one in `host`. `.example.com` includes the subdomains, and `["*"]`
  # turns the check off, for example behind a proxy that does it.
  # hosts: [example.com, .example.com]
  # How long to wait for a client, in milliseconds; 0 turns one off.
  timeouts:
    # For all headers of a request.
    headers: 30000
    # For the next piece of a request body.
    body: 30000
    # For the next request on an open connection. Keep it above the idle time
    # of a load balancer in front of the app.
    idle: 65000
    # For the client to take more of a response.
    write: 60000
  # The most connections open at once, websockets included; more wait. Without
  # it, the limit on open files is the only one.
  # max_connections: 10000
  # The largest `page_size` a request can ask for.
  max_page_size: 100
  # Out of the box middleware configuration. to disable middleware you can changed the `enable` field to `false` of comment the middleware block
  middlewares:
    # For two years a browser opens this host and its subdomains over https only
    # (HSTS), as with Rails' `force_ssl`. The app sits behind a proxy that does
    # the TLS; remove this block when it is served over plain http, or when a
    # subdomain is.
    secure_headers:
      preset: rails
      overrides:
        Strict-Transport-Security: "max-age=63072000; includeSubDomains"
  {%- if settings.asset %}
    {%- if settings.asset.kind == "server" %}
    static:
      enable: true
      must_exist: true
      precompressed: false
      folder:
        uri: "/static"
        path: "assets/static"
      fallback: "assets/static/404.html"
    # Refuses cross-site form posts (Rails' protect_from_forgery).
    forgery_protection:
      enable: true
  {%- elif settings.asset.kind == "client" %}
    fallback:
      enable: false
    # Serves the frontend build. Hashed files under `assets/` are cached
    # for a year; `index.html` is served for client-side routes and is
    # always revalidated.
    spa:
      enable: true
      must_exist: true
      uri: "/"
      path: "frontend/dist"
  {%- elif settings.asset.kind == "inertia" %}
    fallback:
      enable: false
    # Serves the files the frontend build writes. Their names carry a hash, so
    # they are cached for a year. The page itself comes from the controllers.
    static:
      enable: true
      must_exist: false
      precompressed: false
      cache_control: "public, max-age=31536000, immutable"
      folder:
        uri: "/assets"
        path: "frontend/dist/assets"
    # Refuses cross-site form posts (Rails' protect_from_forgery).
    forgery_protection:
      enable: true
  {%- endif -%}

  {%- endif -%}

{%- if settings.background%}

# Worker Configuration
workers:
  # specifies the worker mode. Options:
  #   - BackgroundQueue - Workers operate asynchronously in the background, processing queued.
  #   - ForegroundBlocking - Workers operate in the foreground and block until tasks are completed.
  #   - BackgroundAsync - Workers operate asynchronously in the background, processing tasks with async capabilities.
  mode: {{settings.background.mode}}

  {% if settings.background.mode == "BackgroundQueue" %}
# Queue Configuration
queue:
  kind: {{settings.background.queue_kind}}
  {% if settings.background.queue_kind == "Redis" %}
  # Redis connection URI
  uri: <%= get_env(name="REDIS_URL") %>
  # Dangerously flush all data in Redis on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% elif settings.background.queue_kind == "Postgres" %}
  {%- if settings.db and settings.db.kind == "pg" %}
  # The queue lives in the app database.
  uri: <%= get_env(name="DATABASE_URL") %>
  {%- else %}
  # Postgres connection URI.
  uri: <%= get_env(name="QUEUE_URL") %>
  {%- endif %}
  # Dangerously flush all data in the queue table on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% elif settings.background.queue_kind == "Sqlite" %}
  {%- if settings.db and settings.db.kind == "sqlite" %}
  # The queue lives in the app database.
  uri: <%= get_env(name="DATABASE_URL") %>
  {%- else %}
  # SQLite connection URI
  uri: <%= get_env(name="QUEUE_URL") %>
  {%- endif %}
  # Dangerously flush all data in the queue table on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% endif %}
  {%- endif %}
{%- endif -%}

{%- if settings.mailer %}

# Mailer Configuration.
mailer:
  # SMTP mailer configuration.
  smtp:
    # Enable/Disable smtp mailer.
    enable: true
    # SMTP server host. e.x localhost, smtp.gmail.com
    host: <%= get_env(name="MAILER_HOST") %>
    # SMTP server port
    port: <%= get_env(name="MAILER_PORT", default="587") %>
    # starttls (port 587), implicit (port 465) or none.
    tls: starttls
    auth:
      user: <%= get_env(name="MAILER_USER") %>
      password: <%= get_env(name="MAILER_PASSWORD") %>
    # Override the SMTP hello name (default is the machine's hostname)
    # hello_name:
{%- endif %}

# Cache behind `ctx.cache`. Without this block the cache is `Null`: reads miss and writes error.
cache:
  {%- if settings.db %}
  # Stored in the app database, so it is shared across processes. The table is
  # created automatically.
  kind: Database
  {%- else %}
  # Per-process; use Redis when running more than one process.
  kind: InMem
  {%- endif %}

# Error responses. A failed validation answers `422` with
# `{ error, description, errors: { field: [messages] } }`. Set it to
# `bad_request` for the 1.x shape (`400` with `{ errors: { field: [{ code, message }] } }`).
errors:
  validation_response: unprocessable_entity

# Initializers Configuration
# initializers:
#  oauth2:
#    authorization_code: # Authorization code grant type
#      - client_identifier: google # Identifier for the OAuth2 provider. Replace 'google' with your provider's name if different, must be unique within the oauth2 config.
#        ... other fields

{%- if settings.db or sql_queue %}

# Database Configuration
database:
{%- if settings.db %}
  # Database connection URI. Required — there is no safe default for a
  # production database.
  uri: <%= get_env(name="DATABASE_URL") %>
{%- else %}
  # The app has no tables of its own: this is the database of the queue, which
  # `cargo loco db prepare` creates.
  uri: <%= get_env(name="QUEUE_URL") %>
{%- endif %}
  # When enabled, the sql query will be logged.
  enable_logging: <%= get_env(name="DB_LOGGING", default="false") %>
  # Set the timeout duration when acquiring a connection.
  connect_timeout: <%= get_env(name="DB_CONNECT_TIMEOUT", default="5000") %>
{%- if settings.db and settings.db.kind == "pg" %}
  # Give up a connection whose server says nothing for this long, in
  # milliseconds: a failover or a network that drops packets. Without it such a
  # request waits until TCP gives up, for many minutes. It ends any statement,
  # so keep it above the longest one, migrations included.
  # client_timeout: 35000
{%- endif %}
  # Set the idle duration before closing a connection.
  idle_timeout: <%= get_env(name="DB_IDLE_TIMEOUT", default="300000") %>
  # Minimum number of connections for a pool.
  min_connections: <%= get_env(name="DB_MIN_CONNECTIONS", default="1") %>
  # Maximum number of connections for a pool. Serving real traffic on the
  # development default of 1 serializes every request behind one connection.
  max_connections: <%= get_env(name="DB_MAX_CONNECTIONS", default=get_env(name="RAILS_MAX_THREADS", default="10")) %>
  # Run migration up when application loaded.
  # Of several instances that start together one migrates and the others wait.
  # Turn it off if you migrate as a separate release step.
  auto_migrate: <%= get_env(name="DB_AUTO_MIGRATE", default="true") %>
  # Truncate database when application loaded. This is a dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_truncate: false
  # Recreating schema when application loaded.  This is a dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_recreate: false
{%- endif %}

{%- if settings.auth %}

# Authentication Configuration
auth:
  # JWT authentication
  jwt:
    # Secret key for token generation and verification. Required: a secret
    # committed to the repository is a secret your users can forge tokens with.
    # The app does not start with a secret from development.yaml or test.yaml,
    # nor with a short one. Generate it with `openssl rand -hex 64`.
    secret: <%= get_env(name="JWT_SECRET") %>
    # Token expiration time in seconds
    expiration: 604800 # 7 days
{%- endif %}
{%- if settings.asset and settings.asset.kind == "inertia" and not settings.auth %}

auth:
  # Signs the session cookie, which carries flash messages and validation
  # errors to the next page. The app does not start with a short one or one
  # from development.yaml. Generate it with `openssl rand -hex 64`.
  session:
    secret: <%= get_env(name="SESSION_SECRET") %>
{%- endif %}

# The app's own settings, read as `AppSettings` (src/settings.rs). A block
# that does not match the struct fails boot.
settings:
  # Required in production: no default, so a missing value fails boot.
  support_email: <%= get_env(name="SUPPORT_EMAIL") %>
