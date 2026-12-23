---
title: Send an email
description: Generate a mailer, write templates, and configure SMTP with the right TLS mode.
sidebar:
  order: 24
---

Goal: send a transactional email (welcome message, password reset, notification) from a controller or task, without blocking the request while SMTP does its thing.

A mailer delivers over SMTP in the background, using the same [background job](/docs/how-to/add-worker) infrastructure — calling a mailer enqueues a `MailerWorker` job (on the `"mailer"` queue) and returns immediately.

## 1. Generate a mailer

```sh
cargo loco generate mailer notifications
```

This creates `src/mailers/notifications.rs`, adds `pub mod notifications;` to `src/mailers/mod.rs`, and scaffolds a `welcome/` template directory plus a `shared/` one holding the partials every mailer can extend. (An app with a database already has `PasswordsMailer`, which mails the password reset link from templates in `assets/views/passwords_mailer/`.)

```
src/
  mailers/
    notifications/
      welcome/       <-- one directory per email, holding all its parts
        subject.t
        html.t
        text.t
    shared/          <-- layout partials shared by all mailers, written once
      base.t
      subject.t
      text.t
    notifications.rs <-- mailer definition
```

To add another email, copy `welcome/` to a new directory (say `new_comment/`), point a second `static` at it with `include_dir!`, and add a `send_new_comment` method like `send_welcome`. The rendered subject is trimmed, so the newline at the end of `subject.t` does not end up in the header.

The generated mailer looks like this:

```rust
#![allow(non_upper_case_globals)]
use loco_rs::prelude::*;
use serde_json::json;

static shared: Dir<'_> = include_dir!("src/mailers/shared");
static welcome: Dir<'_> = include_dir!("src/mailers/notifications/welcome");

#[allow(clippy::module_name_repetitions)]
pub struct NotificationsMailer {}
impl Mailer for NotificationsMailer {}
impl NotificationsMailer {
    pub async fn send_welcome(ctx: &AppContext, to: &str, msg: &str) -> Result<()> {
        Self::mail_template_with_shared(
            ctx,
            &welcome,
            &[&shared],
            mailer::Args {
                to: to.to_string(),
                locals: json!({
                  "message": msg,
                  "domain": ctx.config.server.full_url()
                }),
                ..Default::default()
            },
        )
        .await?;
        Ok(())
    }
}
```

A template directory must contain exactly three files — `subject.t`, `html.t`, `text.t` (all Tera templates, rendered against `locals`). Missing any one of them is an error at send time.

## 2. Call it from a controller

```rust
use crate::mailers::notifications::NotificationsMailer;

async fn register(
    State(ctx): State<AppContext>,
    Json(params): Json<RegisterParams>,
) -> Result<Response> {
    // .. register the user ..
    NotificationsMailer::send_welcome(&ctx, &user.email, "Welcome!").await?;
    format::json(())
}
```

`mail`/`mail_template` return as soon as the job is enqueued — actual SMTP delivery happens in a worker process. Inside a `transaction(..)` block the mail goes out after the commit, and not at all after a rollback.

## 3. Configure SMTP

```yaml
# config/development.yaml — local mail catcher (e.g. mailtutan, MailHog)
mailer:
  smtp:
    enable: true
    host: localhost
    port: 1025
    secure: false
```

```yaml
# config/production.yaml — provider requiring implicit TLS on port 465
mailer:
  smtp:
    enable: true
    host: smtp.example.com
    port: 465
    tls: implicit # overrides `secure` — see below
    auth:
      user: postmaster@mg.example.com
      password: "<%= get_env(name='SMTP_PASSWORD') %>"
    hello_name: mail.example.com # optional EHLO client id
```

### Picking the right `tls` mode

`tls` is the authoritative setting; when present it **overrides** the legacy `secure` boolean:

| `tls` value | Port | Behavior |
|---|---|---|
| `starttls` | 587 (typical) | Connects in cleartext, then upgrades with `STARTTLS`. This is what `secure: true` used to (and still does) select. |
| `implicit` | 465 (typical) | Connection is encrypted from the first byte (SMTPS). **Required** for providers that only accept implicit TLS — `STARTTLS` will not work against a 465 listener. |
| `none` | — | Cleartext, no TLS. Local sinks (Mailpit, mailtutan) only. |

If `tls` is omitted, the legacy `secure` field still works: `secure: true` → `starttls`, `secure: false` → `none`. If you're setting up a provider that documents "port 465 / SMTPS," set `tls: implicit` explicitly — `secure: true` alone cannot express that mode.

## 4. Set a default from-address or priority

Override `opts()` on your mailer:

```rust
impl Mailer for NotificationsMailer {
    fn opts() -> MailerOpts {
        MailerOpts {
            from: "Acme <noreply@acme.example>".to_string(),
            reply_to: None,
            priority: 100, // default background-queue priority for mailer jobs
        }
    }
}
```

Mailer jobs enqueue at priority `100` by default (`DEFAULT_MAILER_PRIORITY`) — see [Choose a queue backend](/docs/how-to/choose-queue-backend#priority-queues) for what priority means across queue backends. Raise it if a particular mailer's messages (e.g. password resets) should jump ahead of lower-priority background work.

### A mail with a secret in it

`deliver_later` renders the mail and queues the text. A reset link or a one-time code would sit in the queue table until the mail is sent, and after that until the job is purged. Queue the record instead and make the token in the job. The sign-in that `cargo loco generate authentication` writes does the same, with the address someone typed:

```rust
use loco_rs::prelude::*;

pub struct PasswordResetMailJob;

impl Job for PasswordResetMailJob {
    type Args = User; // queued as the user's id

    async fn perform(ctx: &AppContext, user: User) -> Result<()> {
        PasswordsMailer::reset(ctx, &user)?.deliver_now(ctx).await
    }
}

// in a handler:
PasswordResetMailJob::perform_later(&ctx, &user).await?;
```

## 5. CC, BCC, and threading headers

`Args` (passed to `mail_template`) and `Email` (passed to `mail`) both support `cc`, `bcc`, and a `headers` field for threading:

```rust
Self::mail_template(
    ctx,
    &welcome,
    mailer::Args {
        to: user.email.clone(),
        cc: Some("audit@acme.example".to_string()),
        bcc: Some("archive@acme.example".to_string()),
        headers: Some(mailer::EmailHeaders {
            in_reply_to: Some(original_message_id.clone()),
            references: Some(original_message_id.clone()),
            message_id: None,
        }),
        locals: json!({ "name": user.name }),
        ..Default::default()
    },
)
.await?;
```

`EmailHeaders` maps to `References`/`In-Reply-To`/`Message-ID`, useful for grouping notification emails into a single thread in the recipient's mail client.

## 6. Run the mailer worker

Mailer delivery goes through the background worker infrastructure. With `workers.mode: BackgroundAsync` (what `loco new --bg async` sets up) the job runs inside the server process and nothing else is needed. With `BackgroundQueue`, a worker process must be running to actually send anything:

```sh
cargo loco start --worker            # dedicated worker process
cargo loco start --server-and-worker # server + worker together
```

## 7. Test without sending real email

Set `stub: true` to capture emails instead of sending them:

```yaml
mailer:
  stub: true
```

If mail is dispatched through a worker, set `workers.mode: ForegroundBlocking` in your test config so the send completes synchronously within the test.

```rust
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn registering_sends_a_welcome() -> Result<()> {
    let app = boot_test::<App>().await?;

    // .. call the endpoint that sends an email ..

    app.assert_emails(1);
    Ok(())
}
```

`app.deliveries()` holds the messages, to assert on their content.

## Reference

- All `mailer:` YAML keys: [Configuration reference](/docs/reference/configuration#mailer)
- Worker modes and running a worker process: [Add a background job](/docs/how-to/add-worker)
