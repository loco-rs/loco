# Recipe: authentication

Rails uses `before_action` to require a user. Loco has two tools: a layer that
closes routes (`RequireAuthentication`), and an extractor in the handler
signature that loads the user (`CurrentUser<User>`).

Requires the `auth` feature (on by default). Everything below comes from
`loco_rs::prelude::*`.

## Start from the generator

```sh
cargo loco generate authentication
```

A new app with a database already has its output. It is Rails 8's generator:
sign-in with an email address and a password, and a password reset.

| File | Holds |
|---|---|
| `src/models/user.rs` | `User`: `register`, `find_by_email`, `reset_password`, `sign_out_everywhere`, and `impl SessionUser` |
| `src/models/session.rs` | `Session`: `start`, `end`; one row per signed-in browser or client |
| `src/migrations/..._create_users_and_sessions.rs` | both tables |
| `src/controllers/sessions.rs` | sign in and out |
| `src/controllers/passwords.rs` | mail a reset link, set the new password |
| `src/mailers/passwords_mailer.rs` | `PasswordsMailer::reset` |
| `src/jobs/password_reset_job.rs` | `PasswordResetJob`: takes the address, finds the user, makes the token, sends the mail |
| `tests/requests/sessions.rs`, `passwords.rs` | request tests |

It also wires `src/app.rs` and `config/*.yaml`. There is no registration,
email verification or magic link: `User::register` creates a user, and the
tasks do it from the command line (`password:-` reads the password from standard input):

```sh
cargo loco task user:create email:ann@example.com password:-
cargo loco task user:delete email:ann@example.com --yes
```

(The two tasks come with `loco new`, not with the generator.)

What you get depends on the app:

| App | Sign-in | `auth.strategies` |
|---|---|---|
| has `src/initializers/view_engine.rs` (server-rendered), or Inertia pages | forms at `/session/new` and `/passwords/new`, a session cookie | `[session]` |
| any other | JSON: `POST`/`GET`/`DELETE /api/session`, `POST /api/passwords`, `PATCH /api/passwords/{token}` | `[jwt]` |

In the JSON flavour, `POST /api/session` with `{"email", "password"}` answers
`{"token", "user": {"id", "email"}}`. The token is a JWT that names a row in
`sessions`, so signing out (or deleting the row) revokes it. The `token` column
holds the token in clear, as `has_secure_token` does in Rails. The client gets it
signed, so it signs nobody in without the app's secret; still, never put a
`Session` in a response or a log.

## Which routes need a user

`routes.layer(RequireAuthentication)` in `src/routes.rs` closes every route
drawn there, before or after it, and `allow_unauthenticated` draws the open
ones. Loco's own health checks stay open:

```rust
// src/routes.rs
use loco_rs::prelude::*;

use crate::controllers;

pub fn draw(routes: &mut RouteSet) {
    routes.layer(RequireAuthentication);
    // anyone may read a post; a route drawn outside this block needs a user
    routes.allow_unauthenticated(|routes| {
        routes.resources(resources!(controllers::posts, only: [show]));
    });
}
```

`Hooks::authentication` in `src/app.rs` names the user model:

```rust
fn authentication() -> loco_rs::auth::Authentication {
    loco_rs::auth::Authentication::by::<crate::models::user::User>()
}
```

- `generate scaffold` and `generate controller` draw closed routes in such an
  app; `--no-auth` puts them in `allow_unauthenticated`.
- `Hooks::authentication` names the user model the layer loads. Without it any
  id in the session counts as signed in.
- On one group of routes: `routes.scope("/admin", |admin| { admin.layer(RequireAuthentication); .. })`,
  and `admin.allow_unauthenticated(|admin| ..)` opens some of them. It works
  inside an open block too: there the scope with the layer stays closed.
- A signed-out request is answered before the handler: a browser is sent to
  `auth.session.sign_in_path?return_to=..` when that is set, the rest get `401`.

To let in only some users (an admin area), give the scope a test on the user.
One who is signed in and fails it gets `403`, a signed-out request the same
answer as above:

```rust
// src/routes.rs
pub fn draw(routes: &mut RouteSet) {
    routes.scope("/admin", |admin| {
        admin.layer(RequireUser::that(|user: &User| user.admin));
        admin.resources(resources!(controllers::posts, only: [index]));
    });
}
```

`admin` is a column you add yourself:
`cargo loco generate migration AddAdminToUsers admin:bool!`, `.default(false)`
on it in the migration, and `pub admin: bool` on the model. A test that needs
the record goes in the handler: `Err(Error::CustomError(StatusCode::FORBIDDEN, ErrorDetail::new("forbidden", "..")))`.

## Who is signed in

```rust
use loco_rs::prelude::*;
use crate::models::user::User;

async fn show(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
    format::text(&user.email)
}
```

`CurrentUser<User>` rejects a signed-out request; `MaybeCurrentUser<User>` never
does. Both are the same whatever the strategy, and the user is loaded once per
request.

## Strategies

`auth.strategies` lists how a request may say who it is, tried in order:

| Value | The request carries | `SessionUser` method |
|---|---|---|
| `session` (default) | the signed session cookie | `find_by_session_id` |
| `jwt` | a token at `auth.jwt.location` | `find_by_claims` (default: `find_by_session_id(claims.pid)`) |
| `api_key` | `Authorization: Bearer <key>` | `find_by_api_key` (default: nobody) |

```yaml
auth:
  strategies: [jwt, api_key]
```

For API keys, add a column (`generate migration AddApiKeyToUsers
api_key:string`), a field on `User`, and the method, on the existing
`impl SessionUser for User`:

```rust no-syntax-check="one method of the impl, on the column added above"
async fn find_by_api_key(_ctx: &AppContext, key: &str) -> Result<Option<Self>> {
    Ok(Self::find_by(Self::api_key.eq(key)).await?)
}
```

A `jwt` request is checked like a session: the token's `pid` is the id of a
row in `sessions`, so signing out ends the token too.

## Issuing a token

`loco_rs::auth::jwt::JWT` signs one. The generated `sessions::create` does this
with the `token` of the session it started
(`Session::start(&user, ip, user_agent).await?`):

```rust
fn sign(ctx: &AppContext, session_token: String) -> Result<String> {
    let jwt = ctx.config.get_jwt_config()?;
    loco_rs::auth::jwt::JWT::new(&jwt.secret)
        .generate_token(jwt.expiration, session_token, serde_json::Map::new())
        .map_err(Error::msg)
}
```

## Passwords

`#[has_secure_password]` on a `#[model]` is Rails' `has_secure_password`:

```rust
#[model(crate = loco_rs::orm, timestamps)]
#[has_secure_password(algorithm = argon2id)]
pub struct User {
    pub id: Id<User>,
    #[validate(email, uniqueness)]
    pub email: String,
}
```

- It adds the `password_digest` column and the never-stored `password`,
  `password_confirmation` and `password_challenge`. A password is required and
  must match the confirmation when one is set.
- `algorithm = argon2id` is what generated apps use (passwords up to 1024
  bytes). Without it the digest is bcrypt, as in Rails (up to 72 bytes). Both
  kinds of digest sign in whatever the setting, and with `argon2id`
  `authenticate_by` replaces a bcrypt one when its password is right.
- `authenticate_by` hashes on the blocking pool and takes the same work for an
  unknown address. Sign in with it, not with a finder and `authenticate`.
- Its conditions must name a record: `Cond::always()`, `Cond::all_of([])` or an
  `Option` that is `None` is an `Error::Configuration`, never the first user.
- Set it like a column: `.set(User::password, "..")`. That ends no session, as
  in Rails: in a "change password" action call `user.sign_out_everywhere()`
  after it. The generated `reset_password` does so by itself.
- `user.authenticate("..")`, `User::authenticate_by(User::email.eq(..), "..")`,
  `user.password_reset_token()` and `User::find_by_password_reset_token(token)`.
  A reset token lasts 15 minutes and ends when the password changes.
  `user.reset_password(..)` uses it up: it answers `None` when another request
  used it first, which is the same as an invalid token.
- The migration still declares the column: `t.string("password_digest")`.

`loco_rs::hash` (Argon2id, `random_string`) is for other secrets. Never add
`argon2`, `bcrypt` or `rand`, and never hash in a handler.

A column that must be unreadable in the database takes `#[encrypts]`; see
`model-and-migration.md`.

Rows in `sessions` stay until sign-out or a password reset. Schedule
`Session::purge_older_than(days)`; see `task-and-schedule.md`.

## Rate limit

The generated sign-in and reset mail are limited to 10 requests in 3 minutes
from one address. Any route takes a limit:

```rust
routes
    .get("/posts/{id}", crate::controllers::posts::show)
    .rate_limit(10, std::time::Duration::from_secs(180));
```

For more, `.layer(..)` on a route or a scope takes `RateLimit::new(to, within).by(..).with(..).name(..)`: what to count
by, what to answer, and a name for a second limit on one route. Over the limit
is `429`. Counts live in `ctx.cache`, so with a `Null` cache nothing is limited
and an error is logged.

## Configuration

```yaml
auth:
  strategies: [session]
  session:
    secret: <%= get_env(name="SESSION_SECRET") %>   # signs cookies and reset tokens
    sign_in_path: /session/new
    store: cookie
  jwt:
    secret: <%= get_env(name="JWT_SECRET") %>       # base64
    expiration: 604800    # seconds
```

Production does not start unless both are random and at least 32 characters:
`openssl rand -hex 64`. The ones `loco new` wrote for development and test are
refused there.

Never `std::env::var` in handler code. Token location (bearer header by
default, cookie, query) is `auth.jwt.location`; see **How-to → JWT locations**.

## The cookie session on its own

`Session` from the prelude is the cookie session. The app also has
`models::session::Session`: import one of them under another name
(`use loco_rs::auth::session::Session as Cookies;`, as the generated HTML
controller does). `auth.session.store` is `cookie` (default), `database` or
`redis`, and handler code is the same on all three.

```rust
use loco_rs::auth::session::Session as Cookies;

// renew() rotates the id (fixation); remember()? sets the long-lived cookie
fn sign_in(cookies: Cookies, token: String) -> Result<Response> {
    Ok((cookies.renew().set_user_id(token).remember()?, format::redirect("/")?).into_response())
}

fn sign_out(cookies: Cookies) -> Result<Response> {
    Ok((cookies.clear(), format::redirect("/")?).into_response())
}

// everything with this session id. With `generate authentication` that is one sign-in:
// `user.sign_out_everywhere()` ends them all
async fn sign_out_devices(ctx: &AppContext, id: &str) -> Result<()> {
    loco_rs::auth::session_store::sign_out_everywhere(ctx, id).await?;
    Ok(())
}
```

- `remember_for` (seconds) with `store: cookie` is a boot error: remember-me needs the server to hold the series. So is a `remember_for` that is not longer than `ttl` (server-side idle timeout, default 1 day; the session cookie has no `Max-Age`, `max_age` is cookie-store only). `.remember()?` errors on the cookie store. Also boot errors: `ttl: 0`, `remember_for` over 400 days, `remember_cookie_name` equal to `cookie_name`. A rotated token lost to a panic or failed write looks like theft and signs the user out everywhere, by design. The series has a fixed lifetime (rotation never extends it) and a replayed old token signs the user out everywhere. The `redis` store needs a single node (no Cluster).
- `store: database` needs a database driver feature (`sqlite` or `postgres`); `redis` needs the `redis` feature. `db prepare` and `db migrate` create the tables, or the first use does.
- Server-side stores need the `auth_session` middleware: do not remove it in `Hooks::middleware`.
- Signed out, `CurrentUser` redirects navigational requests to `auth.session.sign_in_path?return_to=<path>` and answers `401` otherwise. Tune it with config, not a custom extractor: `navigational_formats` (default `[html]`; add `turbo_stream` for Hotwire) and `return_to_param`. For anything else override `SessionUser::on_signed_out` (Devise's failure app); `session::signed_out(parts, ctx)` is the default to fall back to.
- `session.flash("notice", "Saved")?`, `.flash_errors(&errors)?` and `.flash_input(&params)?` carry a message, validation errors and the submitted form (minus secrets) across one redirect; templates read them with `flash()`, `old(name=)` and `field_errors(name=)`. See `recipes/endpoint.md` (Forms).

## OAuth sign-in

The `oauth` feature adds `/auth/{provider}` routes:
`cargo loco generate oauth github`. With this authentication, `on_sign_in`
finds or creates the user, starts a session
(`Session::start(&user, RemoteIP::None, None).await?`) and returns its token
(`Ok(SignIn::new(session.token))`).

OAuth signs in with the cookie, so `auth.strategies` must contain `session`
(an API app has `[jwt]`), and its routes must be open
(`allow_unauthenticated`).

- `/auth/{provider}?return_to=/path` picks where the user lands (same-site paths only; `auth.oauth.origin_param` renames it). Without it, `SignIn::redirect_to`, then `auth.oauth.after_sign_in_path`, then a same-site `Referer` decide. Never redirect to a `return_to` yourself without `loco_rs::auth::session::safe_return_to`.
- `OAuthHandler::on_failure(ctx, parts, failure)` gets the callback request's `Parts`. The state cookie is encrypted.

## In tests

With `[session]`, `sign_in(&mut request, &ctx, session.token.clone())` from
`loco_rs::testing::prelude` signs in on any store. With `[jwt]`, post to
`/api/session` and send `.authorization_bearer(&token)`. See
`recipes/testing.md`.

## Incoming webhooks (GitHub, Stripe, another Loco app)

Do not hand-roll `Hmac<Sha256>` in a handler, and do not read the secret with
`std::env::var`. Put it under `webhooks:` in config and take `SignedWebhook<S>`:

```yaml
webhooks:
  github:
    secret: <%= get_env(name="GITHUB_WEBHOOK_SECRET") %>
  stripe:
    secret: <%= get_env(name="STRIPE_WEBHOOK_SECRET") %>
    scheme: timestamped        # hmac (default) | timestamped | loco
```

```rust
use loco_rs::prelude::*;

pub struct GitHub;
impl WebhookSource for GitHub {
    const NAME: &'static str = "github"; // the key under `webhooks:`
}

async fn github(hook: SignedWebhook<GitHub>) -> Result<Response> {
    let event: serde_json::Value = hook.json()?;    // not `Json<T>`: the body is already consumed
    let kind = hook.header("X-GitHub-Event");
    // ... enqueue a worker; answer fast
    format::empty()
}
```

- It consumes the body: last extractor, no `Json<T>` alongside it.
- Missing/wrong signature or a stale timestamp is 401; an unparseable header
  is 400; a missing config entry or empty secret is 500.
- Request tests: `loco_rs::controller::extractor::webhook::sign(&config, body, now)`
  returns the headers to send.
- Leave webhook routes open (`allow_unauthenticated`), and if the app uses CSRF
  (forgery protection) middleware, exempt them: senders cannot send a CSRF
  token.
