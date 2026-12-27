[workspace]

[package]
name = "{{settings.package_name}}"
version = "0.1.0"
edition = "2021"
publish = false
default-run = "{{settings.module_name}}-cli"

# See more keys and their definitions at https://doc.rust-lang.org/cargo/reference/manifest.html

{%- if settings.db %}

[features]
default = ["console"]
# `cargo loco console`, `eval` and `runner`. To leave them out of a release:
# `cargo build --release --no-default-features`.
console = ["loco-rs/console"]
{%- endif %}

# A statement without `.await` does nothing: an error, not a warning.
[lints.rust]
unused_must_use = "deny"

# Nor does `let _ = statement;`, and it hides an error: use `?`.
[lints.clippy]
let_underscore_must_use = "deny"

[workspace.dependencies]
loco-rs = { {{settings.loco_version_text}} {%- if not settings.features.default_features  %}, default-features = false {%- endif %} }

[dependencies]
loco-rs = { workspace = true {% if settings.features.names | length > 0 %}, features = [{% for name in settings.features.names %}"{{ name }}"{% if not loop.last %}, {% endif %}{% endfor %}]{% endif %} }
serde = { version = "1", features = ["derive"] }
serde_json = { version = "1" }
tokio = { version = "1.45", default-features = false, features = [
  "rt-multi-thread",
] }
async-trait = { version = "0.1" }
axum = { version = "0.8" }
tracing = { version = "0.1" }
tracing-subscriber = { version = "0.3", features = ["env-filter", "json"] }
regex = { version = "1.11" }
{%- if settings.db %}
chrono = { version = "0.4", features = ["serde"] }
# ts-rs derives the TypeScript bindings for the `views` (the typed JSON API
# contract). Present for every db app; the SPA frontend consumes the exports,
# and a headless app can still emit them for external consumers.
ts-rs = { version = "12", features = ["chrono-impl", "serde-compat"] }
{%- endif %}

{%- if settings.mailer %}
include_dir = { version = "0.7" }
{%- endif %}

{%- if settings.asset %}
{%- if settings.asset.kind == "server" %}
# view engine i18n
fluent-templates = { version = "0.15", default-features = false, features = ["macros", "tera", "walkdir"] }
unic-langid = { version = "0.9" }
# /view engine
{%- endif %}
axum-extra = { version = "0.10", features = ["form"] }
{%- endif %}

[[bin]]
name = "{{settings.module_name}}-cli"
path = "src/bin/main.rs"
required-features = []

{%- if settings.os == "windows" %}
[[bin]]
name = "tool"
path = "src/bin/tool.rs"
required-features = []
{%- endif %}

[dev-dependencies]
# `testing` leaves out the HTML selector assertions (`assert_css_*`); use
# `features = ["testing-html"]` to get them, at the cost of a slower first
# `cargo test`.
loco-rs = { workspace = true, features = ["testing"] }
insta = { version = "1.34", features = ["filters"] }


# Dev builds keep file and line tables (backtraces, panics, `RUST_BACKTRACE`)
# but skip full variable debug info. This roughly halves the rebuild time after
# an edit and the size of `target/`. For a debugger, use the `debugging`
# profile: `cargo build --profile debugging`.
[profile.dev]
debug = "line-tables-only"
# Without this, the dependencies optimised below also go through ThinLTO, one
# crate at a time: a slower first build, and no faster an app.
lto = "off"

# Dependencies build without debug info and without their own debug checks. Your
# crates keep both, so backtraces and overflow panics in app code work as before.
[profile.dev.package."*"]
opt-level = 0
debug = false
debug-assertions = false
overflow-checks = false

# Loco keeps its checks, and its generators exist only with them.
[profile.dev.package.loco-rs]
opt-level = 1
debug-assertions = true
overflow-checks = true
[profile.dev.package.loco-core]
opt-level = 1
debug-assertions = true
overflow-checks = true
[profile.dev.package.loco-gen]
debug-assertions = true
{%- if settings.db %}
[profile.dev.package.loco-orm]
opt-level = 0
debug-assertions = true
overflow-checks = true

# Password hashing and SQL are too slow unoptimised.
[profile.dev.package.argon2]
opt-level = 3
[profile.dev.package.blake2]
opt-level = 3
[profile.dev.package.bcrypt]
opt-level = 3
[profile.dev.package.blowfish]
opt-level = 3
[profile.dev.package.sqlx-core]
opt-level = 3
[profile.dev.package.base64]
opt-level = 1
{%- if settings.db.kind == "pg" %}
[profile.dev.package.sqlx-postgres]
opt-level = 3
# Every connection hashes the password some thousand times (SCRAM-SHA-256).
[profile.dev.package.sha2]
opt-level = 3
{%- else %}
[profile.dev.package.sqlx-sqlite]
opt-level = 3
[profile.dev.package.libsqlite3-sys]
opt-level = 1
[profile.dev.package.sha2]
opt-level = 1
{%- endif %}
{%- endif %}

# Every request runs these; lightly optimised, they cost little to build.
[profile.dev.package.http]
opt-level = 1
[profile.dev.package.hyper]
opt-level = 1
[profile.dev.package.httparse]
opt-level = 1
[profile.dev.package.http-body]
opt-level = 1
[profile.dev.package.http-body-util]
opt-level = 1
[profile.dev.package.axum]
opt-level = 1
[profile.dev.package.axum-core]
opt-level = 1
[profile.dev.package.tower]
opt-level = 1
[profile.dev.package.tracing-core]
opt-level = 1
[profile.dev.package.tracing-subscriber]
opt-level = 1
[profile.dev.package.sharded-slab]
opt-level = 1
[profile.dev.package.serde_core]
opt-level = 1
[profile.dev.package.serde_json]
opt-level = 1
[profile.dev.package.zmij]
opt-level = 1
[profile.dev.package.bytes]
opt-level = 1
[profile.dev.package.memchr]
opt-level = 1
[profile.dev.package.hashbrown]
opt-level = 1
[profile.dev.package.chrono]
opt-level = 1

# Dependencies as one unit each: a smaller binary in the same build time. As one
# unit, the framework itself would build for longer.
[profile.release.package."*"]
codegen-units = 1
[profile.release.package.loco-core]
codegen-units = 16
{%- if settings.db %}
[profile.release.package.loco-orm]
codegen-units = 16
{%- endif %}

# What the Dockerfile ships: the whole program optimised at once, for size. The
# binary is much smaller and uses less memory, but every build of it takes
# minutes. `cargo build --release` stays quick to repeat.
[profile.deploy]
inherits = "release"
opt-level = "s"
lto = "fat"
codegen-units = 1

# Full debug info for stepping through code in a debugger.
[profile.debugging]
inherits = "dev"
debug = true
