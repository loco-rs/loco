---
title: Send an email
description: Generate a mailer, write templates, and configure SMTP with the right TLS mode.
sidebar:
  order: 24
---

Goal: send a transactional email (welcome message, password reset, notification) from a controller or task, without blocking the request while SMTP does its thing.

A mailer method builds a mail, and the caller chooses when it is sent. `deliver_later` renders the mail, queues a `DeliverMailJob` on the `"mailer"` queue and returns; a [worker](/docs/how-to/add-worker) then sends it over SMTP. `deliver_now` sends it before it returns and queues nothing. Loco registers `DeliverMailJob` itself, so `Hooks::jobs` does not list it.

## 1. Generate a mailer

```sh
cargo loco generate mailer user welcome
```

This creates `src/mailers/user_mailer.rs`, adds `pub mod user_mailer;` to `src/mailers/mod.rs`, and writes the templates of the `welcome` mail and the layouts they extend. `UserMailer` works as the name too; name several mails to get several.

```
src/mailers/user_mailer.rs
assets/views/
  layouts/mailer.html.tera
  layouts/mailer.text.tera
  user_mailer/welcome.html.tera
  user_mailer/welcome.text.tera
tests/mailers/user_mailer.rs
```

The test renders the mail and checks its subject, its recipient and both bodies. Nothing is sent.

A release build reads the templates of a mail once, so restart it after you edit one. A debug build reads them for every mail.

(A new app with a database already has `PasswordsMailer`, which mails the password reset link.)

A mailer is a struct with one function per mail. The function returns a `Mail`; the caller decides when it is sent:

```rust
use loco_rs::prelude::*;
use serde::Serialize;

use crate::models::user::User;

pub struct UserMailer;

impl Mailer for UserMailer {}

/// What the `welcome` templates see (`assets/views/user_mailer/`).
#[derive(Debug, Serialize)]
pub struct Welcome {
    pub email: String,
}

impl UserMailer {
    pub fn welcome(user: &User) -> Mail<Welcome> {
        let locals = Welcome { email: user.email.clone() };
        Self::mail("welcome", locals)
            .to(&user.email)
            .subject("Welcome")
    }
}
```

The templates are Tera, and extend the layout:

```html
{% extends "layouts/mailer.html.tera" %}
{% block content %}
<h1>Welcome</h1>
<p>You signed up as {{ email }}.</p>
{% endblock content %}
```

A mail is rendered outside a request, so a template cannot build a URL. Build it in the function with `ctx.url_for(..)` and pass it in as a local.

To add another mail, add a function, its locals and its two templates.

## 2. Call it from a controller

```rust
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{mailers::user_mailer::UserMailer, models::user::User};

#[derive(FilteredDebug, Deserialize)]
struct RegisterParams {
    email: String,
    password: String,
}

async fn register(
    State(ctx): State<AppContext>,
    Json(params): Json<RegisterParams>,
) -> Result<Response> {
    let user = User::new()
        .set(User::email, params.email)
        .set(User::password, params.password)
        .create()
        .await?;
    UserMailer::welcome(&user).deliver_later(&ctx).await?;
    format::json(())
}
```

`deliver_later` returns as soon as the job is enqueued; the SMTP delivery happens in a worker, as the `DeliverMailJob` that `cargo loco jobs list` shows. `deliver_now` sends before it returns. Inside a `transaction(..)` block the mail goes out after the commit, and not at all after a rollback.

## 3. Configure SMTP

```yaml
# config/development.yaml — local mail catcher (e.g. mailtutan, MailHog)
mailer:
  smtp:
    enable: true
    host: localhost
    port: 1025
    tls: none
```

```yaml
# config/production.yaml — provider requiring implicit TLS on port 465
mailer:
  smtp:
    enable: true
    host: smtp.example.com
    port: 465
    tls: implicit
    auth:
      user: postmaster@mg.example.com
      password: "<%= get_env(name='SMTP_PASSWORD') %>"
    hello_name: mail.example.com # optional EHLO client id
```

### Picking the right `tls` mode

`tls` says how the connection is encrypted. Without it, Loco uses `starttls`:

| `tls` value | Port | Behavior |
|---|---|---|
| `starttls` | 587 (typical) | Connects in cleartext, then upgrades with `STARTTLS`. A server that does not offer the upgrade is refused, and gets no password. |
| `implicit` | 465 (typical) | Connection is encrypted from the first byte (SMTPS). **Required** for providers that only accept implicit TLS — `STARTTLS` will not work against a 465 listener. |
| `none` | — | Cleartext, no TLS. Local sinks (Mailpit, mailtutan) only. |

The server has 60 seconds to take a mail, plus 1 second for every 100 kB. After that the delivery job fails, as on any other mail error: it is logged, and a queue keeps it as `failed`, so you can retry it with `cargo loco jobs retry`.

`secure: true` and `secure: false` are the 1.x way to write `tls: starttls` and `tls: none`. They are deprecated and will be removed in 3.0.

## 4. Set defaults and a priority

`defaults()` is Rails' `default from: ..`: what every mail of the mailer has unless the mail says otherwise. `opts()` holds the queue priority:

```rust
use loco_rs::{mailer::MailerOpts, prelude::*};

impl Mailer for UserMailer {
    fn defaults() -> MailDefaults {
        MailDefaults::new()
            .from("Acme <noreply@acme.example>")
            .reply_to("support@acme.example")
    }

    fn opts() -> MailerOpts {
        MailerOpts { priority: 200, ..Default::default() }
    }
}
```

Mails sent with `deliver_later` are queued at priority `100` by default (`DEFAULT_MAILER_PRIORITY`) — see [Choose a queue backend](/docs/how-to/choose-queue-backend#priority-queues) for what priority means across queue backends. Raise it if a particular mailer's messages (e.g. password resets) should jump ahead of lower-priority background work.

### A mail with a secret in it

`deliver_later` renders the mail and queues the text. `cargo loco jobs list` and `jobs show` leave the text out, but the queue has it: a reset link or a one-time code would sit in the queue table until the mail is sent, and after that until the job is purged. Queue the record instead and make the token in the job. The sign-in that `cargo loco generate authentication` writes does the same, with the address someone typed:

```rust
use loco_rs::prelude::*;

use crate::models::user::User;

pub struct PasswordsMailer;

impl Mailer for PasswordsMailer {}

// No `Debug`, so the link is not printed by accident.
#[derive(serde::Serialize)]
pub struct Reset {
    pub reset_url: String,
}

impl PasswordsMailer {
    pub fn reset(ctx: &AppContext, user: &User) -> Result<Mail<Reset>> {
        let token = user.password_reset_token()?;
        let reset_url = format!("{}/passwords/{token}/edit", ctx.config.server.full_url());
        Ok(Self::mail("reset", Reset { reset_url })
            .to(&user.email)
            .subject("Reset your password"))
    }
}

pub struct PasswordResetMailJob;

impl Job for PasswordResetMailJob {
    type Args = User; // queued as the user's id

    async fn perform(ctx: &AppContext, user: User) -> Result<()> {
        PasswordsMailer::reset(ctx, &user)?.deliver_now(ctx).await
    }
}
```

In a handler:

```rust
PasswordResetMailJob::perform_later(&ctx, &user).await?;
```

## 5. CC, BCC, and headers

```rust
impl UserMailer {
    pub fn reply(user: &User, original_message_id: &str) -> Mail<Welcome> {
        Self::mail("reply", Welcome { email: user.email.clone() })
            .to(&user.email)
            .cc("audit@acme.example")
            .bcc("archive@acme.example")
            .header("In-Reply-To", original_message_id)
            .header("References", original_message_id)
            .subject("Re: your ticket")
    }
}
```

`In-Reply-To` and `References` group mails into one thread in the recipient's mail client.

## 6. Run the mailer worker

Mailer delivery goes through the background worker infrastructure. With `workers.mode: BackgroundAsync` (what `loco new --bg async` sets up) the job runs inside the server process and nothing else is needed. With `BackgroundQueue`, a worker process must be running to actually send anything:

```sh
cargo loco start --worker            # dedicated worker process
cargo loco start --server-and-worker # server + worker together
```

## 7. Test without sending real email

Set `stub: true` to capture emails instead of sending them. `boot_test` does so whatever the config says:

```yaml
mailer:
  stub: true
```

With `workers.mode: ForegroundBlocking`, which `loco new` writes in `config/test.yaml`, a mail sent with `deliver_later` is captured before the call returns. With `BackgroundQueue`, call `app.perform_enqueued_jobs().await?` first.

```rust
use loco_rs::testing::prelude::*;
use myapp::app::App;

#[tokio::test]
async fn registering_sends_a_welcome() -> Result<()> {
    let app = boot_test::<App>().await?;

    // .. call the endpoint that sends an email ..

    app.assert_emails(1);
    Ok(())
}
```

`app.deliveries()` holds the messages, to assert on their content.

## 8. Look at a mail in the browser

A preview shows a rendered mail at `http://localhost:5150/_loco/mailers`, as Rails' `/rails/mailers` does, and sends nothing. Give each mail a name and sample data in `src/app.rs`:

```rust
use loco_rs::{app::Hooks, mailer::MailPreviews, prelude::*};

use crate::{mailers::user_mailer::UserMailer, models::user::User};

async fn after_context(ctx: AppContext) -> Result<AppContext> {
    ctx.shared_store
        .insert(MailPreviews::new().add("user_mailer/welcome", |_ctx| async {
            let user = User::query().first().await?.or_err("create a user first")?;
            Ok(UserMailer::welcome(&user))
        }));
    Ok(ctx)
}
```

Production does not serve them.

## Reference

- All `mailer:` YAML keys: [Configuration reference](/docs/reference/configuration#mailer)
- Worker modes and running a worker process: [Add a background job](/docs/how-to/add-worker)
