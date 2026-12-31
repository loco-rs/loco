//! Mail previews: look at a rendered mail in the browser without sending it,
//! as Rails' `/rails/mailers`.
//!
//! Register a sample mail per action, for example from `after_context`:
//!
//! ```rust,ignore (needs an app)
//! ctx.shared_store.insert(
//!     MailPreviews::new().add("post_mailer/updated", |_ctx| async {
//!         Ok(PostMailer::updated(&sample_post(), "ann@example.com"))
//!     }),
//! );
//! ```
//!
//! They are served at `/_loco/mailers`, and only outside production.

use std::{fmt::Write as _, future::Future, pin::Pin, sync::Arc};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use super::{Mail, RenderedMail};
use crate::{app::AppContext, environment::Environment, Error, Result};

type Builder =
    dyn Fn(AppContext) -> Pin<Box<dyn Future<Output = Result<RenderedMail>> + Send>> + Send + Sync;

/// The sample mails the preview route can show, by name.
#[derive(Clone, Default)]
pub struct MailPreviews {
    entries: Vec<(String, Arc<Builder>)>,
}

impl std::fmt::Debug for MailPreviews {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.names()).finish()
    }
}

impl MailPreviews {
    /// No previews yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a preview named like `post_mailer/updated`. `build` returns the
    /// mail for sample data; it is rendered but never sent.
    #[must_use]
    pub fn add<T, F, Fut>(mut self, name: &str, build: F) -> Self
    where
        T: Serialize + Send + Sync + 'static,
        F: Fn(AppContext) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Mail<T>>> + Send + 'static,
    {
        let build = Arc::new(build);
        self.entries.push((
            name.to_string(),
            Arc::new(move |ctx: AppContext| {
                let build = build.clone();
                Box::pin(async move {
                    let mail = build(ctx.clone()).await?;
                    mail.render(&ctx)
                })
            }),
        ));
        self
    }

    /// The preview names, in the order they were added.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.entries.iter().map(|(n, _)| n.as_str()).collect()
    }

    async fn render(&self, ctx: &AppContext, name: &str) -> Result<Option<RenderedMail>> {
        match self.entries.iter().find(|(n, _)| n == name) {
            Some((_, build)) => build(ctx.clone()).await.map(Some),
            None => Ok(None),
        }
    }
}

/// Adds the preview routes to `app` when the app has registered previews and
/// is not running in production.
pub(crate) fn mount(app: axum::Router<AppContext>, ctx: &AppContext) -> axum::Router<AppContext> {
    if !enabled(ctx) || !ctx.shared_store.contains::<MailPreviews>() {
        return app;
    }
    app.route("/_loco/mailers", axum::routing::get(index))
        .route("/_loco/mailers/", axum::routing::get(index))
        .route("/_loco/mailers/{*name}", axum::routing::get(show))
}

fn enabled(ctx: &AppContext) -> bool {
    ctx.environment != Environment::Production
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

async fn index(State(ctx): State<AppContext>) -> Response {
    if !enabled(&ctx) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let previews = ctx.shared_store.get::<MailPreviews>().unwrap_or_default();
    let mut body = String::from("<h1>Mailer previews</h1><ul>");
    for name in previews.names() {
        let name = escape(name);
        let _ = write!(
            body,
            "<li><a href=\"/_loco/mailers/{name}\">{name}</a></li>"
        );
    }
    body.push_str("</ul>");
    Html(body).into_response()
}

/// Which part of the mail to show.
#[derive(Debug, Deserialize)]
struct PartQuery {
    part: Option<String>,
}

async fn show(
    State(ctx): State<AppContext>,
    Path(name): Path<String>,
    Query(query): Query<PartQuery>,
) -> Result<Response> {
    if !enabled(&ctx) {
        return Ok(StatusCode::NOT_FOUND.into_response());
    }
    let previews = ctx.shared_store.get::<MailPreviews>().unwrap_or_default();
    let Some(mail) = previews.render(&ctx, &name).await? else {
        return Err(Error::NotFound);
    };
    Ok(match query.part.as_deref() {
        Some("text") => (
            [(
                axum::http::header::CONTENT_TYPE,
                "text/plain; charset=utf-8",
            )],
            mail.text.unwrap_or_default(),
        )
            .into_response(),
        Some("html") => Html(mail.html.unwrap_or_default()).into_response(),
        _ => {
            let link = |part: &str| format!("/_loco/mailers/{}?part={part}", escape(&name));
            let mut page = format!(
                "<dl><dt>From</dt><dd>{}</dd><dt>To</dt><dd>{}</dd><dt>Subject</dt><dd>{}</dd></dl>",
                escape(mail.from.as_deref().unwrap_or(super::DEFAULT_FROM_SENDER)),
                escape(&mail.to.join(", ")),
                escape(&mail.subject),
            );
            if mail.html.is_some() {
                let _ = write!(
                    page,
                    "<p><a href=\"{0}\">html</a></p><iframe src=\"{0}\" width=\"100%\" height=\"600\"></iframe>",
                    link("html")
                );
            }
            if mail.text.is_some() {
                let _ = write!(page, "<p><a href=\"{}\">text</a></p>", link("text"));
            }
            Html(page).into_response()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mailer::Mailer;

    struct Sample;
    impl Mailer for Sample {}

    #[tokio::test]
    async fn an_unknown_preview_is_none() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        assert!(MailPreviews::new()
            .render(&ctx, "a/b")
            .await
            .unwrap()
            .is_none());
    }

    #[test]
    fn names_keep_their_order() {
        let previews = MailPreviews::new()
            .add("a/one", |_| async { Ok(Mail::new::<Sample>("x", ())) })
            .add("a/two", |_| async { Ok(Mail::new::<Sample>("x", ())) });
        assert_eq!(previews.names(), ["a/one", "a/two"]);
    }

    async fn get(ctx: AppContext, uri: &str) -> (StatusCode, String) {
        use tower::ServiceExt;
        let app = axum::Router::new()
            .route("/_loco/mailers/", axum::routing::get(index))
            .route("/_loco/mailers/{*name}", axum::routing::get(show))
            .with_state(ctx);
        let res = app
            .oneshot(
                axum::http::Request::builder()
                    .uri(uri)
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = res.status();
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    #[tokio::test]
    async fn the_index_lists_previews() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.shared_store.insert(
            MailPreviews::new().add("a/one", |_| async { Ok(Mail::new::<Sample>("x", ())) }),
        );
        let (status, body) = get(ctx, "/_loco/mailers/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("a/one"), "{body}");
    }

    #[tokio::test]
    async fn production_has_no_previews() {
        let mut ctx = crate::tests_cfg::app::get_app_context().await;
        ctx.environment = Environment::Production;
        let (status, _) = get(ctx, "/_loco/mailers/").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn an_unknown_preview_is_not_found() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let (status, _) = get(ctx, "/_loco/mailers/nope/none").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
}
