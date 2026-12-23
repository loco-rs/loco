# Recipe: sending email

Never hand-build an SMTP client, and never add `lettre` — Loco ships the mailer
and wires the transport into `AppContext`.

```sh
cargo loco generate mailer account
```

That creates `src/mailers/account.rs` plus a template directory per message.

## The mailer

```rust
#![allow(non_upper_case_globals)]

use loco_rs::prelude::*;
use serde_json::json;

use crate::models::user::User;

static welcome: Dir<'_> = include_dir!("src/mailers/account/welcome");

pub struct AccountMailer {}
impl Mailer for AccountMailer {}

impl AccountMailer {
    /// # Errors
    /// When email sending fails.
    pub async fn send_welcome(ctx: &AppContext, user: &User) -> Result<()> {
        Self::mail_template(
            ctx,
            &welcome,
            mailer::Args {
                to: user.email.clone(),
                locals: json!({
                    "email": user.email,
                    // Built from the route, not typed out: see "Building URLs"
                    // in `endpoint.md`. A mailer renders outside a request, so
                    // the URL is made here and passed in. (`sessions::new` is
                    // the sign-in form of a server-rendered app.)
                    "signInUrl": ctx.url_for(crate::controllers::sessions::new, ())?,
                }),
                ..Default::default()
            },
        )
        .await?;
        Ok(())
    }
}
```

Points that are easy to get wrong:

- `impl Mailer for AccountMailer {}` — the trait is empty; it exists to give you
  `Self::mail_template`.
- Templates are embedded at compile time via `include_dir!`, so the path in
  `include_dir!` is relative to the crate root and the directory must exist at
  build time.
- `#![allow(non_upper_case_globals)]` is needed because the convention names
  these statics in lowercase after the template directory.
- `mailer::Args` is `..Default::default()`-friendly; `to` and `locals` are the
  fields you normally set.
- `locals` is a `serde_json::Value` — those keys are what the template renders.
- `ctx.url_for` works wherever the mail is sent from — a handler, a worker, a
  task, a seed: boot fills the route table in every process. Only a context
  you build by hand (not booted) has an empty one, and `url_for` then says so.

## Templates

```
src/mailers/account/welcome/
  subject.t
  html.t
  text.t
```

Each is a Tera template rendered with `locals`:

```
Welcome {{ email }}!

Sign in: {{ signInUrl }}
```

## Calling it

From a controller — one line, after the model work:

```rust
let user = User::register(&params.email, &params.password).await?;
AccountMailer::send_welcome(&ctx, &user).await?;
```

For anything slow or non-critical to the response, enqueue instead — send the
mail from inside a `Job` so a flaky SMTP server cannot fail the
user's request. See `background-job.md`.

## `Mail` with templates on disk

The generated `PasswordsMailer` shows the other shape: a `Mail` built from
`assets/views/passwords_mailer/reset.{html,text}.tera` and sent by a
job, `src/jobs/password_reset_mail_job.rs`:

```rust no-syntax-check="fragment of a handler"
PasswordResetMailJob::perform_later(&ctx, &user).await?;
```

`mail.deliver_later(&ctx)` queues the rendered text. For a mail that carries a
token, queue the record and make the token in the job, as above: the queue table
then never holds it.

## Configuration

`config/<env>.yaml` — never `std::env::var` in mailer code:

```yaml
mailer:
  smtp:
    enable: true
    host: localhost
    port: 1025
    secure: false
    # auth:
    #   user: <%= get_env(name="SMTP_USER", default="") %>
    #   password: <%= get_env(name="SMTP_PASSWORD", default="") %>
```

Secrets reach the app through **config-level env interpolation**
(`<%= get_env(...) %>`), which is the sanctioned path. Reading env vars directly
from application code is not.

## In development and tests

Loco ships a stub transport. In `config/test.yaml`:

```yaml
mailer:
  stub: true
```

Then assert on delivered mail in a request test rather than standing up a real
SMTP server:

```rust
let deliveries = ctx.mailer.deliveries();
assert_eq!(deliveries.count, 1);
assert!(deliveries.messages[0].contains("expected text"));
```

`Deliveries { count: usize, messages: Vec<String> }` — full rendered messages,
headers included. See `testing.md` for the surrounding test.
