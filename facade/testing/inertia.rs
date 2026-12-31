//! Reading Inertia pages in request tests.

use axum_test::TestResponse;
use serde_json::Value;

const OPEN: &str = r#"<script data-page="app" type="application/json">"#;

/// The page object of an [Inertia](crate::controller::inertia) response.
///
/// It holds `component`, `props`, `url`, `version` and `flash`, read from the
/// HTML a browser visit gets or the JSON the Inertia client gets.
///
/// ```rust,ignore (needs an app)
/// let page = inertia_page(&app.request.get("/posts").await);
/// assert_eq!(page["component"], "posts/Index");
/// ```
///
/// # Panics
///
/// When the response is not an Inertia page.
#[must_use]
pub fn inertia_page(res: &TestResponse) -> Value {
    let text = res.text();
    let page = text.split_once(OPEN).map_or(text.as_str(), |(_, rest)| {
        rest.split_once("</script>").map_or(rest, |(page, _)| page)
    });
    serde_json::from_str::<Value>(page)
        .ok()
        .filter(|page| page["component"].is_string())
        .unwrap_or_else(|| panic!("{} is not an Inertia page: {text}", res.status_code()))
}

#[cfg(test)]
mod tests {
    use axum::{response::Html, routing::get, Json, Router};
    use axum_test::TestServer;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn reads_the_html_and_the_json_page() {
        let page = json!({ "component": "Home", "props": { "title": "Hi" } });
        let html = format!("<body>{OPEN}{page}</script><div id=\"app\"></div></body>");
        let app = Router::new()
            .route("/html", get(|| async { Html(html) }))
            .route("/json", get(|| async { Json(page) }));
        let server = TestServer::new(app).unwrap();

        for path in ["/html", "/json"] {
            let page = inertia_page(&server.get(path).await);
            assert_eq!(page["component"], "Home", "{path}");
        }
    }

    #[tokio::test]
    #[should_panic(expected = "is not an Inertia page")]
    async fn another_response_is_not_a_page() {
        let server =
            TestServer::new(Router::new().route("/", get(|| async { Json(json!({})) }))).unwrap();
        let _ = inertia_page(&server.get("/").await);
    }
}
