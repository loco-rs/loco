{%- set sql_queue = settings.background and settings.background.queue_kind in ["Postgres", "Sqlite"] -%}
# Loco configuration file documentation

# Application logging configuration
logger:
  # Enable or disable logging.
  enable: false
  # Enable pretty backtrace (as RUST_BACKTRACE=1)
  pretty_backtrace: true
  # Log level, options: trace, debug, info, warn or error.
  level: debug
  # Define the logging format. options: compact, pretty or json
  format: compact
  # By default the logger has filtering only logs that came from your code or logs that came from `loco` framework. to see all third party libraries
  # Uncomment the line below to override to see all third party libraries you can enable this config and override the logger filters.
  # override_filter: trace

# Web server configuration
server:
  # Port on which the server will listen. the server binding is 0.0.0.0:{PORT}
  port: 5150
  # The UI hostname or IP address that mailers will point to.
  host: http://localhost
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
    # Off, as in production, so an unmatched URL gets `errors/404.html`
    # (the fallback middleware would answer it with its own page).
    fallback:
      enable: false
  {%- elif settings.asset.kind == "client" %} 
    fallback:
      enable: false
    # Serves the frontend build. Hashed files under `assets/` are cached
    # for a year; `index.html` is served for client-side routes and is
    # always revalidated.
    spa:
      enable: true
      # The tests run before the build, which imports the types they write.
      must_exist: false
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
  mode: ForegroundBlocking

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
  uri: <%= get_env(name="DATABASE_URL", default="postgres://loco:loco@localhost:5432/{{settings.package_name}}_test") %>
  {%- else %}
  # Postgres connection URI. `cargo loco db prepare` creates the database.
  uri: <%= get_env(name="QUEUE_URL", default="postgres://loco:loco@localhost:5432/{{settings.package_name}}_test") %>
  {%- endif %}
  # Dangerously flush all data in the queue table on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% elif settings.background.queue_kind == "Sqlite" %}
  # SQLite connection URI
  uri: <%= get_env(name="QUEUE_URL", default="sqlite://loco_test.sqlite?mode=rwc") %>
  # Dangerously flush all data in the queue table on startup. dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_flush: false
  {% endif %}
  {%- endif %}
{%- endif -%}

{%- if settings.mailer %}

# Mailer Configuration.
mailer:
  stub: true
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
  uri: <%= get_env(name="DATABASE_URL", default="{{settings.db.endpoint | replace(from='NAME', to=settings.package_name) | replace(from='ENV', to='test')}}") %>
{%- else %}
  # The app has no tables of its own: this is the database of the queue, which
  # `cargo loco db prepare` creates.
{%- if settings.background.queue_kind == "Postgres" %}
  uri: <%= get_env(name="QUEUE_URL", default="postgres://loco:loco@localhost:5432/{{settings.package_name}}_test") %>
{%- else %}
  uri: <%= get_env(name="QUEUE_URL", default="sqlite://loco_test.sqlite?mode=rwc") %>
{%- endif %}
{%- endif %}
  # When enabled, the sql query will be logged.
  enable_logging: false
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
  # Run migration up when application loaded
  auto_migrate: true
  # Truncate database when application loaded. This is a dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_truncate: true
  # Recreating schema when application loaded.  This is a dangerous operation, make sure that you using this flag only on dev environments or test mode
  dangerously_recreate: true
{%- endif %}

{%- if settings.auth %}

# Authentication Configuration
auth:
  # JWT authentication
  jwt:
    # Secret key for token generation and verification
    secret: TestOnly{{48 | random_string }}
    # Token expiration time in seconds
    expiration: 604800 # 7 days
{%- endif %}
{%- if settings.asset and settings.asset.kind == "inertia" and not settings.auth %}

auth:
  # Signs the session cookie, which carries flash messages and validation
  # errors to the next page. Production reads it from SESSION_SECRET.
  session:
    secret: test-only-{{48 | random_string }}
{%- endif %}

# The app's own settings, read as `AppSettings` (src/settings.rs).
settings:
  support_email: support@example.com
