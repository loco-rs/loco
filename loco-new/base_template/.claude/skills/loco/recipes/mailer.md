# Recipe: sending email

Never hand-build an SMTP client, and never add `lettre` — Loco ships the mailer
and wires the transport into `AppContext`.

```sh
cargo loco generate mailer account welcome
```

That creates `src/mailers/account_mailer.rs` with `AccountMailer::welcome`, and
its templates in `assets/views/account_mailer/`, and a test of the rendered mail in
`tests/mailers/account_mailer.rs`. `AccountMailer` works as the name too. Name several mails to get several.

## The mailer

One struct per mailer, one function per mail. The function returns a `Mail`; the
caller decides when it is sent.

```rust
use loco_rs::prelude::*;
use serde::Serialize;

use crate::models::user::User;

pub struct AccountMailer;

impl Mailer for AccountMailer {
    fn defaults() -> MailDefaults {
        MailDefaults::new().from("Acme <hello@acme.example>")
    }
}

/// What the `welcome` templates see.
#[derive(Debug, Serialize)]
pub struct Welcome {
    pub email: String,
    pub home_url: String,
}

impl AccountMailer {
    pub fn welcome(ctx: &AppContext, user: &User) -> Result<Mail<Welcome>> {
        let locals = Welcome {
            email: user.email.clone(),
            home_url: ctx.config.server.full_url(),
        };
        Ok(Self::mail("welcome", locals).to(&user.email).subject("Welcome"))
    }
}
```

- `Self::mail("welcome", ..)` renders `account_mailer/welcome.html.tera` and
  `welcome.text.tera`.
- The function takes `ctx` only when it builds a URL: a mail is rendered outside
  a request, so make the URL here and pass it in as a local. For a page of the
  app, name its handler: `ctx.url_for(controllers::posts::show, &post)?`. That
  works in a handler, a worker, a task or a seed.
- The locals are a struct of yours. Never put a model in it.
- `.cc(..)`, `.bcc(..)`, `.reply_to(..)` and `.header(name, value)` go on the
  mail, or on `MailDefaults` for every mail of the mailer.

## Templates

```
assets/views/
  layouts/mailer.html.tera         the frame every mail shares
  layouts/mailer.text.tera
  account_mailer/welcome.html.tera
  account_mailer/welcome.text.tera
```

Each is a Tera template that fills the layout's block:

```jinja
{% extends "layouts/mailer.text.tera" %}
{% block content %}
Welcome {{ email }}!

Start here: {{ home_url }}
{% endblock content %}
```

A release build reads a mail's templates once, like the views: restart it after
you edit one. A debug build reads them for every mail.

## Calling it

From a controller — one line, after the model work:

```rust
use serde::Deserialize;

use crate::{mailers::account_mailer::AccountMailer, models::user::User};

#[derive(FilteredDebug, Deserialize)]
pub struct RegisterParams {
    pub email: String,
    pub password: String,
}

pub async fn create(
    State(ctx): State<AppContext>,
    Json(params): Json<RegisterParams>,
) -> Result<Response> {
    let user = User::new()
        .set(User::email, &params.email)
        .set(User::password, &params.password)
        .create()
        .await?;
    AccountMailer::welcome(&ctx, &user)?.deliver_later(&ctx).await?;
    format::render().status(StatusCode::CREATED).empty()
}
```

`deliver_later` sends it from the queue, so a slow SMTP server does not hold up
the request; `deliver_now` waits for it, for a task or a console.

`mail.deliver_later(&ctx)` queues the rendered text. For a mail that carries a
token, queue the record (or the address) and make the token in the job, as the generated `src/jobs/password_reset_job.rs` does: the queue table
then never holds it.

In a model callback, take the `ctx` from `AppContext::current()`; see
`background-job.md`, "From a model callback".

## Configuration

`config/<env>.yaml` — never `std::env::var` in mailer code:

```yaml
mailer:
  smtp:
    enable: true
    host: localhost
    port: 1025
    tls: none          # starttls (default) | implicit (port 465) | none
    # auth:
    #   user: '<%= get_env(name="SMTP_USER", default="") %>'
    #   password: '<%= get_env(name="SMTP_PASSWORD", default="") %>'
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
