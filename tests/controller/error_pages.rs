//! The `error_pages` middleware: browsers get `views/errors/<status>.html`,
//! everyone else gets the unchanged JSON body.

use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    middleware::from_fn,
    routing::{get, post},
    Extension, Router,
};
use loco_rs::{
    controller::{
        middleware::{
            self,
            error_pages::{error_pages_middleware, ErrorPages},
            MiddlewareLayer as _,
        },
        views::{engines::TeraView, ViewEngine},
    },
    prelude::*,
    tests_cfg,
};
use tower::ServiceExt as _;

const PAGE_404: &str = "<h1>page {{ status }} {{ code }}</h1>\
    {% if description %}<p>{{ description }}</p>{% endif %}";
const PAGE_500: &str = "<h1>page {{ status }} {{ code }}</h1>\
    {% if description %}<p>leaked: {{ description }}</p>{% endif %}";

#[derive(Debug, thiserror::Error)]
#[error("the ledger said: card 4242 declined")]
struct LedgerDown;

impl HttpError for LedgerDown {
    fn status(&self) -> StatusCode {
        StatusCode::INTERNAL_SERVER_ERROR
    }
}

async fn missing() -> Result<Response> {
    Err(Error::NotFound)
}

async fn ledger() -> Result<Response> {
    Err(LedgerDown.into())
}

/// A view engine holding exactly `templates`. The directory (if any) must
/// outlive the requests, so it is returned alongside.
#[cfg(not(feature = "embedded-assets"))]
fn view(templates: &[(&str, &str)]) -> (TeraView, Option<tree_fs::Tree>) {
    let mut builder = tree_fs::TreeBuilder::default().drop(true);
    // `from_custom_dir` wants the directory to exist even with no templates.
    builder = builder.add("views/.keep", "");
    for (name, content) in templates {
        builder = builder.add(format!("views/{name}"), content);
    }
    let tree = builder.create().expect("create views folder");
    let view =
        TeraView::from_custom_dir(&tree.root.join("views"), |_| Ok(())).expect("build view engine");
    (view, Some(tree))
}

#[cfg(feature = "embedded-assets")]
fn view(templates: &[(&str, &str)]) -> (TeraView, Option<tree_fs::Tree>) {
    let mut tera = tera::Tera::default();
    tera.add_raw_templates(templates.iter().copied())
        .expect("add templates");
    (
        TeraView {
            tera: tera.into(),
            default_context: tera::Context::new(),
        },
        None,
    )
}

fn app(view: TeraView) -> Router {
    Router::new()
        .route("/missing", get(missing))
        .route("/form", post(missing))
        .route("/ledger", get(ledger))
        .layer(from_fn(error_pages_middleware))
        .layer(Extension(ViewEngine::from(view)))
}

async fn call(app: Router, req: Request<Body>) -> (StatusCode, Option<String>, String) {
    let res = app.oneshot(req).await.expect("infallible");
    let status = res.status();
    let content_type = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body = to_bytes(res.into_body(), usize::MAX)
        .await
        .expect("read body");
    (
        status,
        content_type,
        String::from_utf8(body.to_vec()).expect("utf-8 body"),
    )
}

fn get_with_accept(uri: &str, accept: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header(header::ACCEPT, accept)
        .body(Body::empty())
        .unwrap()
}

const BROWSER_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

/// The JSON body `Error::NotFound` answers with, without the middleware.
async fn plain_not_found_json() -> String {
    let res = Error::NotFound.into_response();
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(body.to_vec()).unwrap()
}

#[tokio::test]
async fn html_404_renders_template_when_present() {
    let (view, _tree) = view(&[("errors/404.html", PAGE_404)]);
    let (status, content_type, body) =
        call(app(view), get_with_accept("/missing", BROWSER_ACCEPT)).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(content_type.as_deref(), Some("text/html; charset=utf-8"));
    assert!(body.contains("<h1>page 404 not_found</h1>"), "{body}");
}

#[tokio::test]
async fn json_404_unchanged_with_template_present() {
    let (view, _tree) = view(&[("errors/404.html", PAGE_404)]);
    let (status, content_type, body) =
        call(app(view), get_with_accept("/missing", "application/json")).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_ne!(content_type.as_deref(), Some("text/html; charset=utf-8"));
    assert_eq!(body, plain_not_found_json().await);
}

#[tokio::test]
async fn form_post_with_accept_html_gets_page() {
    let (view, _tree) = view(&[("errors/404.html", PAGE_404)]);
    let req = Request::builder()
        .method("POST")
        .uri("/form")
        .header(header::ACCEPT, BROWSER_ACCEPT)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("title=hello"))
        .unwrap();
    let (status, content_type, body) = call(app(view), req).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(content_type.as_deref(), Some("text/html; charset=utf-8"));
    assert!(body.contains("page 404"), "{body}");
}

#[tokio::test]
async fn no_template_means_json() {
    let (view, _tree) = view(&[]);
    let (status, _content_type, body) =
        call(app(view), get_with_accept("/missing", BROWSER_ACCEPT)).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, plain_not_found_json().await);
}

#[tokio::test]
async fn broken_template_falls_back_to_json() {
    let (view, _tree) = view(&[("errors/404.html", r#"{{ throw(message="boom") }}"#)]);
    let (status, _content_type, body) =
        call(app(view), get_with_accept("/missing", BROWSER_ACCEPT)).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, plain_not_found_json().await);
}

#[tokio::test]
async fn server_error_page_hides_description() {
    let (view, _tree) = view(&[("errors/500.html", PAGE_500)]);
    let (status, content_type, body) =
        call(app(view), get_with_accept("/ledger", BROWSER_ACCEPT)).await;

    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(content_type.as_deref(), Some("text/html; charset=utf-8"));
    assert!(
        body.contains("<h1>page 500 internal_server_error</h1>"),
        "{body}"
    );
    assert!(!body.contains("leaked"), "{body}");
    assert!(!body.contains("4242"), "{body}");
}

#[tokio::test]
async fn pages_false_disables() {
    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    assert!(ErrorPages::new(&ctx).is_enabled());

    // Always in the default stack, just inside `fallback`.
    let names: Vec<&str> = middleware::default_stack(&ctx)
        .into_layers()
        .iter()
        .map(|m| m.name())
        .collect();
    let at = names
        .iter()
        .position(|n| *n == "error_pages")
        .expect("error_pages is in the default stack");
    assert_eq!(names.get(at + 1), Some(&"fallback"), "{names:?}");

    ctx.config.errors.pages = false;
    assert!(!ErrorPages::new(&ctx).is_enabled());
}

/// The layer the default stack installs keeps the view engine it finds on the
/// first browser request and renders every later page from it; API requests
/// stay JSON throughout.
#[tokio::test]
async fn the_installed_layer_renders_from_its_cached_view() {
    let ctx: AppContext = tests_cfg::app::get_app_context().await;
    let (view, _tree) = view(&[("errors/404.html", PAGE_404)]);
    let routes = Router::<AppContext>::new().route("/missing", get(missing));
    let app = ErrorPages::new(&ctx)
        .apply(routes)
        .expect("apply error_pages")
        .layer(Extension(ViewEngine::from(view)))
        .with_state(ctx);

    for _ in 0..2 {
        let (status, content_type, body) =
            call(app.clone(), get_with_accept("/missing", BROWSER_ACCEPT)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(content_type.as_deref(), Some("text/html; charset=utf-8"));
        assert!(body.contains("<h1>page 404 not_found</h1>"), "{body}");

        let (status, _, body) = call(
            app.clone(),
            get_with_accept("/missing", "application/json, text/html;q=0.1"),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(body, plain_not_found_json().await);
    }
}
