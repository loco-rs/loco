{%- set sql_queue = settings.background and settings.background.queue_kind in ["Postgres", "Sqlite"] -%}
# Loco configuration file documentation

# Application logging configuration
logger:
  # Enable or disable logging.
  enable: true
  # Enable pretty backtrace (as RUST_BACKTRACE=1)
  pretty_backtrace: true
  # Log level, options: trace, debug, info, warn or error.
  level: <%= get_env(name="LOG_LEVEL", default=get_env(name="RAILS_LOG_LEVEL", default="debug")) %>
  # Define the logging format. options: rails, compact, pretty or json
  # `rails` prints one block per request with its SQL.
  format: rails
  # By default the logger has filtering only logs that came from your code or logs that came from `loco` framework. to see all third party libraries
  # Uncomment the line below to override to see all third party libraries you can enable this config and override the logger filters.
  # override_filter: trace

# Web server configuration
server:
  # Port on which the server will listen. the server binding is 0.0.0.0:{PORT}
  # Every Loco app defaults to 5150, so a second one on this machine will
  # collide. Override without editing this file: `PORT=5151 cargo loco start`.
  port: <%= get_env(name="PORT", default="5150") %>
  # Binding for the server (which interface to bind to)
  binding: <%= get_env(name="BINDING", default="localhost") %>
  # The UI hostname or IP address that mailers will point to.
  host: http://localhost
  # How long to wait for a client, in milliseconds; 0 turns one off.
  # `headers`: all headers of a request. `body`: the next piece of a body.
  # `idle`: the next request on an open connection; keep it above the idle
  # time of a load balancer. `write`: the client taking more of a response.
  # timeouts: { headers: 30000, body: 30000, idle: 65000, write: 60000 }
  # The largest `page_size` a request can ask for.
  max_page_size: 100
  # Out of the box middleware configuration. to disable middleware you can changed the `enable` field to `false` of comment the middleware block
  middlewares:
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
  uri: <%= get_env(name="REDIS_URL", default="redis://127.0.0.1") %>
  # Dangerously flush all data in Redis on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% elif settings.background.queue_kind == "Postgres" %}
  {%- if settings.db and settings.db.kind == "pg" %}
  # The queue lives in the app database.
  uri: <%= get_env(name="DATABASE_URL", default="postgres://loco:loco@localhost:5432/{{settings.package_name}}_development") %>
  {%- else %}
  # Postgres connection URI. `cargo loco db prepare` creates the database.
  uri: <%= get_env(name="QUEUE_URL", default="postgres://loco:loco@localhost:5432/{{settings.package_name}}_development") %>
  {%- endif %}
  # Dangerously flush all data in the queue table on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% elif settings.background.queue_kind == "Sqlite" %}
  {%- if settings.db and settings.db.kind == "sqlite" %}
  # The queue lives in the app database.
  uri: <%= get_env(name="DATABASE_URL", default="{{settings.db.endpoint | replace(from='NAME', to=settings.package_name) | replace(from='ENV', to='development')}}") %>
  {%- else %}
  # SQLite connection URI
  uri: <%= get_env(name="QUEUE_URL", default="sqlite://loco_development.sqlite?mode=rwc") %>
  {%- endif %}
  # Dangerously flush all data in the queue table on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% endif %}
  {%- endif %}
{%- endif -%}

{%- if settings.mailer %}

# Mailer Configuration.
mailer:
  # Sending mail in development needs something listening on the port below.
  # Run a local catcher — mailpit, MailHog or maildev all default to SMTP on
  # 1025 with a web inbox on 8025 — e.g. `docker run -p 1025:1025 -p 8025:8025
  # axllent/mailpit`, then read the mail at http://localhost:8025.
  # Prefer not to run one? Set `stub: true` here (as `config/test.yaml` does)
  # to record deliveries in memory instead of sending them.
  # SMTP mailer configuration.
  smtp:
    # Enable/Disable smtp mailer.
    enable: true
    # SMTP server host. e.x localhost, smtp.gmail.com
    host: <%= get_env(name="MAILER_HOST", default="localhost") %>
    # SMTP server port
    port: 1025
    # starttls (port 587), implicit (port 465) or none.
    tls: none
    # auth:
    #   user:
    #   password:
    # Override the SMTP hello name (default is the machine's hostname)
    # hello_name:
{%- endif %}

# Cache behind `ctx.cache`. Without this block the cache is `Null`: reads miss and writes error.
cache:
  kind: InMem
  # Maximum number of entries (least recently used are evicted). Default 33554432.
  # max_capacity: 10000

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
  # Database connection URI
  uri: <%= get_env(name="DATABASE_URL", default="{{settings.db.endpoint | replace(from='NAME', to=settings.package_name) | replace(from='ENV', to='development')}}") %>
{%- else %}
  # The app has no tables of its own: this is the database of the queue, which
  # `cargo loco db prepare` creates.
{%- if settings.background.queue_kind == "Postgres" %}
  uri: <%= get_env(name="QUEUE_URL", default="postgres://loco:loco@localhost:5432/{{settings.package_name}}_development") %>
{%- else %}
  uri: <%= get_env(name="QUEUE_URL", default="sqlite://loco_development.sqlite?mode=rwc") %>
{%- endif %}
{%- endif %}
  # When enabled, the sql query will be logged.
  enable_logging: <%= get_env(name="DB_LOGGING", default="false") %>
  # Set the timeout duration when acquiring a connection.
  connect_timeout: <%= get_env(name="DB_CONNECT_TIMEOUT", default="5000") %>
  # Set the idle duration before closing a connection.
  idle_timeout: <%= get_env(name="DB_IDLE_TIMEOUT", default="300000") %>
  # Minimum number of connections for a pool.
  min_connections: <%= get_env(name="DB_MIN_CONNECTIONS", default="1") %>
{%- if (settings.db and settings.db.kind == "pg") or (not settings.db and settings.background.queue_kind == "Postgres") %}
  # Maximum number of connections for a pool. More than one, so code that holds
  # a transaction (or a lock) while another query or a background job needs a
  # connection does not stall until `connect_timeout` fails it.
  max_connections: <%= get_env(name="DB_MAX_CONNECTIONS", default=get_env(name="RAILS_MAX_THREADS", default="5")) %>
{%- else %}
  # Maximum number of connections for a pool. One for SQLite: it has a single
  # writer, and a second pooled connection only waits on `busy_timeout`.
  max_connections: <%= get_env(name="DB_MAX_CONNECTIONS", default=get_env(name="RAILS_MAX_THREADS", default="1")) %>
{%- endif %}
  # End each statement with a comment naming the controller and action.
  query_log_tags: true
  # Run migration up when application loaded
  auto_migrate: true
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
    # Secret key for token generation and verification. Made for this app, and
    # for development only: production reads JWT_SECRET and refuses this one.
    secret: DevelopmentOnly/{{48 | random_string }}
    # Token expiration time in seconds
    expiration: 604800 # 7 days
    # Where to read the token from. Omitted => `Authorization: Bearer <token>`.
    # A cookie or query parameter is a single map with a `from:` tag:
    #
    # location:
    #   from: Cookie
    #   name: auth_token
    #
    # `from:` is one of Bearer, Cookie, Query. Cookie and Query also take a
    # `name:`. A YAML list of these tries each in order and uses the first
    # that yields a token. See https://loco.rs/docs/how-to/jwt-locations
{%- endif %}
{%- if settings.asset and settings.asset.kind == "inertia" and not settings.auth %}

auth:
  # Signs the session cookie, which carries flash messages and validation
  # errors to the next page. Made for this app, and for development only:
  # production reads SESSION_SECRET and refuses this one.
  session:
    secret: development-only-{{48 | random_string }}
{%- endif %}

# The app's own settings, read as `AppSettings` (src/settings.rs): validated at
# boot in `Hooks::after_context`, then `Settings(s): Settings<AppSettings>` in a
# handler or `ctx.settings::<AppSettings>()?` anywhere else.
settings:
  support_email: <%= get_env(name="SUPPORT_EMAIL", default="support@example.com") %>
