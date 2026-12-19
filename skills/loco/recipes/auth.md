# Recipe: authentication

Rails uses `before_action :authenticate_user!`. Loco has no inheritance, so
authentication is an **extractor in the handler signature**. The type system
enforces it: a handler that takes `auth::JWT` cannot run unauthenticated.

Requires the `auth` feature (on by default). `auth` comes from
`loco_rs::prelude::*`.

## There are two types named `JWT` — do not mix them up

| Type | What it is |
|---|---|
| `loco_rs::controller::extractor::auth::JWT` | the **extractor** you put in a handler signature (`auth::JWT`) |
| `loco_rs::auth::jwt::JWT` | the **config/signing** type — `new(secret)`, `generate_token(...)`, `validate(...)` |

In app code you almost always want the first, reached as `auth::JWT`.

## Protect a handler

```rust
use loco_rs::prelude::*;

#[debug_handler]
async fn current(auth: auth::JWT, State(ctx): State<AppContext>) -> Result<Response> {
    let user = User::find_by_pid(&auth.claims.pid, &ctx.db).await?;
    format::json(UserResponse::from(&user))
}
```

`auth.claims` is `UserClaims` — `pid` plus any custom claims you signed. The
extractor rejects the request with 401 before your body runs, so there is no
"if not logged in" branch to write.

Three extractors:

| Extractor | Use |
|---|---|
| `auth::JWT` | you only need the claims |
| `auth::JWTWithUser<T>` | you need the loaded user; `T: Authenticable` |
| `auth::ApiToken<T>` | API-key auth via the user's `api_key` |

**Every auth extractor requires `State<AppContext>` in the same signature**,
even when the handler never touches `ctx`. Without it Axum cannot infer the
router's state type and the build fails with a message that names neither auth
nor Loco:

```
the trait bound `AppContext: FromRef<()>` is not satisfied
```

So bind it and ignore it:

```rust
#[debug_handler]
async fn whoami(
    auth: auth::ApiToken<User>,
    State(_ctx): State<AppContext>,
) -> Result<Response> {
    format::json(MachineIdentity::from(&auth.user))
}
```

`JWTWithUser` saves you the lookup:

```rust
async fn current(
    auth: auth::JWTWithUser<User>,
    State(ctx): State<AppContext>,
) -> Result<Response> {
    format::json(UserResponse::from(&auth.user))
}
```

## Make your model authenticable

The generated auth scaffold does this for you. It is what lets the extractor
find a user:

```rust
#[async_trait]
impl Authenticable for User {
    async fn find_by_api_key(api_key: &str, db: &Db) -> ModelResult<Self> {
        Ok(Self::find_by(Self::api_key.eq(api_key), db).await.required()?)
    }
    async fn find_by_claims_key(claims_key: &str, db: &Db) -> ModelResult<Self> {
        Self::find_by_pid(claims_key, db).await
    }
}
```

## Issue a token

```rust
let jwt_secret = ctx.config.get_jwt_config()?;
let token = user
    .generate_jwt(&jwt_secret.secret, jwt_secret.expiration)
    .or_else(|_| unauthorized("unauthorized!"))?;
```

## Passwords

Use `loco_rs::hash` — never add `argon2`, `bcrypt`, or `rand`:

```rust
let hashed = hash::hash_password(&params.password)?;
let valid  = hash::verify_password(&params.password, &user.password);
```

`hash::random_string(len)` covers token generation.

Hashing belongs on the model (`User::create_with_password`), not in a handler.

## Configuration

```yaml
auth:
  jwt:
    secret: <%= get_env(name="JWT_SECRET", default="...") %>
    expiration: 604800    # seconds
```

Secrets arrive through config env-interpolation. Never `std::env::var` in
handler code.

Token location is configurable — bearer header (default), cookie, or query
param. See the docs under **How-to → JWT locations** rather than parsing headers
yourself.

## Sessions, OAuth sign-in and remember me

The `auth` feature gives `Session`, `CurrentUser<U>` and `MaybeCurrentUser<U>`; `oauth` adds `/auth/{provider}` routes (`cargo loco generate oauth github`). `auth.session.store` is `cookie` (default), `database` or `redis`, and handler code is identical on all three. Pick a server-side store when sessions must be revocable. The `database` store writes on a connection of its own, like the `Database` cache (see `cache.md`): a sign-in or sign-out inside a `db.transaction(..)` block is not undone when the block rolls back, and where no second connection can work it fails at once.

```rust no-syntax-check="handler body fragments using `?`, shown side by side"
// sign in: renew() rotates the id (fixation); remember()? sets the long-lived cookie
Ok((session.renew().set_user_id(pid).remember()?, format::redirect("/")?))
// sign out
Ok((session.clear(), format::redirect("/")?))
// every device, sessions and remember tokens
loco_rs::auth::session_store::sign_out_everywhere(&ctx, &pid).await?;
```

- `remember_for` (seconds) with `store: cookie` is a boot error: remember-me needs the server to hold the series. So is a `remember_for` that is not longer than `ttl` (server-side idle timeout, default 1 day; the session cookie has no `Max-Age`, `max_age` is cookie-store only). `.remember()?` errors on the cookie store. Also boot errors: `ttl: 0`, `remember_for` over 400 days, `remember_cookie_name` equal to `cookie_name`. A rotated token lost to a panic or failed write looks like theft and signs the user out everywhere, by design. The series has a fixed lifetime (rotation never extends it) and a replayed old token signs the user out everywhere. The `redis` store needs a single node (no Cluster).
- `store: database` needs a database driver feature (`sqlite` or `postgres`); `redis` needs the `redis` feature. Tables are created on first use.
- Server-side stores need the `auth_session` middleware: keep it if you override `Hooks::middlewares`.
- Signed out, `CurrentUser` redirects navigational requests to `auth.session.sign_in_path?return_to=<path>` and answers `401` otherwise. Tune it with config, not a custom extractor: `navigational_formats` (default `[html]`; add `turbo_stream` for Hotwire) and `return_to_param`. For anything else override `SessionUser::on_signed_out(ctx, parts)` (Devise's failure app); `session::signed_out(parts, ctx)` is the default to fall back to.
- `/auth/{provider}?return_to=/path` picks where the user lands (same-site paths only; `auth.oauth.origin_param` renames it). Without it, `SignIn::redirect_to`, then `auth.oauth.after_sign_in_path`, then a same-site `Referer` decide. Never redirect to a `return_to` yourself without `oauth::state::safe_return_to`.
- `OAuthHandler::on_failure(ctx, parts, failure)` gets the callback request's `Parts` (headers, view engine). The state cookie is encrypted (`oauth` builds on `auth`, which includes encrypted cookies).
- `session.flash("notice", "Saved")?`, `.flash_errors(&errors)?` and `.flash_input(&params)?` carry a message, validation errors and the submitted form (minus passwords) across one redirect; templates read them with `flash()`, `old(name=)` and `field_errors(name=)`. It is its own signed cookie, shown by the first non-redirect HTML page, on every store. See `recipes/endpoint.md` (Forms).
- In tests, `sign_in(&mut request, &ctx, pid)` from `loco_rs::testing::prelude` signs in on any store; see `recipes/testing.md`.

## Incoming webhooks (GitHub, Stripe, another Loco app)

Do not hand-roll `Hmac<Sha256>` in a handler, and do not read the secret with
`std::env::var`. Put it under `webhooks:` in config and take `SignedWebhook<S>`:

```yaml
webhooks:
  github:
    secret: <%= get_env(name="GITHUB_WEBHOOK_SECRET", default="") %>
  stripe:
    secret: <%= get_env(name="STRIPE_WEBHOOK_SECRET", default="") %>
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
- If the app uses CSRF (forgery protection) middleware, exempt the webhook
  routes from it: senders cannot send a CSRF token.

## Scaffold the whole thing

A new app created with the SaaS/auth starter already ships registration, login,
verification, forgot/reset password, and magic link — with the model methods,
mailers, and request tests. Read `examples/demo/src/controllers/auth.rs` and
`examples/demo/src/models/users.rs` before writing auth by hand; they are the
reference implementation of every pattern in this file.
