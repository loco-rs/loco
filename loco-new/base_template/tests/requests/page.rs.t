{%- if not settings.db %}
use loco_rs::testing::prelude::*;
use {{settings.module_name}}::app::App;
{%- endif %}
use serial_test::serial;

/// The server-side rendered root page.
///
/// This asserts the whole path end to end — route, `ViewEngine` extractor,
/// Tera lookup, i18n function — rather than just a 200. `tests/views` renders
/// the same template directly, but nothing connected it to a route, which is
/// exactly how the starter came to ship a template that no request could
/// reach.
#[tokio::test]
#[serial]
async fn can_get_home_page() {
{%- if settings.db %}
    crate::support::request(|request, _ctx| async move {
{%- else %}
    request::<App, _, _>(|request, _ctx| async move {
{%- endif %}
        let res = request.get("/").await;

        assert_eq!(res.status_code(), 200);
        assert!(
            res.text().contains("Hello World"),
            "expected the rendered view, got: {}",
            res.text()
        );
    })
    .await;
}

/// A browser asking for a page that does not exist gets
/// `assets/views/errors/404.html`, still with a 404. The `error_pages`
/// middleware renders it; `config/test.yaml` turns the `fallback` middleware
/// off (as production does) so the unmatched route reaches it.
#[tokio::test]
#[serial]
async fn unknown_page_renders_the_html_404() {
{%- if settings.db %}
    crate::support::request(|request, _ctx| async move {
{%- else %}
    request::<App, _, _>(|request, _ctx| async move {
{%- endif %}
        let res = request
            .get("/no/such/page")
            .add_header(axum::http::header::ACCEPT, "text/html")
            .await;

        assert_eq!(res.status_code(), 404);
        assert!(
            res.text().contains("404 not_found"),
            "expected the errors/404.html page, got: {}",
            res.text()
        );
    })
    .await;
}
