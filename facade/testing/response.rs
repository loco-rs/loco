//! Rails' `assert_response`.

use axum::http::{header::LOCATION, StatusCode};
use axum_test::TestResponse;

/// What [`assert_response`] expects: a kind of answer, or one status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expected {
    /// Any `2xx`: Rails' `:success`.
    Success,
    /// Any `3xx`: Rails' `:redirect`.
    Redirect,
    /// `404`: Rails' `:missing`.
    Missing,
    /// Any `5xx`: Rails' `:error`.
    Error,
    /// This status.
    Status(StatusCode),
}

impl From<StatusCode> for Expected {
    fn from(status: StatusCode) -> Self {
        Self::Status(status)
    }
}

impl From<u16> for Expected {
    /// # Panics
    ///
    /// When `status` is not a status code (`100` to `999`).
    fn from(status: u16) -> Self {
        Self::Status(StatusCode::from_u16(status).expect("a status code"))
    }
}

impl Expected {
    fn matches(self, status: StatusCode) -> bool {
        match self {
            Self::Success => status.is_success(),
            Self::Redirect => status.is_redirection(),
            Self::Missing => status == StatusCode::NOT_FOUND,
            Self::Error => status.is_server_error(),
            Self::Status(expected) => status == expected,
        }
    }

    fn describe(self) -> String {
        match self {
            Self::Success => "2XX: success".into(),
            Self::Redirect => "3XX: redirect".into(),
            Self::Missing => "404: missing".into(),
            Self::Error => "5XX: error".into(),
            Self::Status(status) => named(status),
        }
    }
}

fn named(status: StatusCode) -> String {
    let code = status.as_u16();
    status
        .canonical_reason()
        .map_or_else(|| code.to_string(), |reason| format!("{code}: {reason}"))
}

/// Asserts the status of a response. Unlike `assert_status`, a failure shows
/// where the response redirects to, or its body.
///
/// ```rust,ignore (needs an app)
/// assert_response(&app.request.get("/posts").await, Expected::Success);
/// assert_response(&app.request.post("/posts").await, 422);
/// ```
///
/// # Panics
///
/// When the response has another status.
#[track_caller]
pub fn assert_response(response: &TestResponse, expected: impl Into<Expected>) {
    let expected = expected.into();
    let status = response.status_code();
    if expected.matches(status) {
        return;
    }
    let mut message = format!(
        "Expected response to be a <{}>, but was a <{}>",
        expected.describe(),
        named(status)
    );
    if let Some(to) = response.maybe_header(LOCATION) {
        message.push_str(" redirect to <");
        message.push_str(&String::from_utf8_lossy(to.as_bytes()));
        message.push('>');
    }
    let body = String::from_utf8_lossy(response.as_bytes());
    if !body.is_empty() {
        message.push_str("\nResponse body: ");
        message.push_str(&body);
    }
    panic!("{message}");
}

#[cfg(test)]
mod tests {
    use axum::{response::Redirect, routing::get, Router};
    use axum_test::TestServer;

    use super::*;

    fn server() -> TestServer {
        let app = Router::new()
            .route("/ok", get(|| async { StatusCode::CREATED }))
            .route("/moved", get(|| async { Redirect::to("/session/new") }))
            .route(
                "/invalid",
                get(|| async { (StatusCode::UNPROCESSABLE_ENTITY, "title can't be blank") }),
            )
            .route("/broken", get(|| async { StatusCode::BAD_GATEWAY }));
        TestServer::new(app).unwrap()
    }

    #[tokio::test]
    async fn kinds_and_statuses_match() {
        let server = server();
        let created = server.get("/ok").await;
        assert_response(&created, Expected::Success);
        assert_response(&created, 201);
        assert_response(&created, StatusCode::CREATED);
        assert_response(&server.get("/moved").await, Expected::Redirect);
        assert_response(&server.get("/nowhere").await, Expected::Missing);
        assert_response(&server.get("/broken").await, Expected::Error);
    }

    #[tokio::test]
    #[should_panic(
        expected = "Expected response to be a <2XX: success>, but was a <303: See Other> redirect to </session/new>"
    )]
    async fn a_redirect_says_where_to() {
        assert_response(&server().get("/moved").await, Expected::Success);
    }

    #[tokio::test]
    #[should_panic(
        expected = "Expected response to be a <200: OK>, but was a <422: Unprocessable Entity>\nResponse body: title can't be blank"
    )]
    async fn a_failure_shows_the_body() {
        assert_response(&server().get("/invalid").await, 200);
    }

    #[tokio::test]
    #[should_panic(expected = "Expected response to be a <404: missing>, but was a <422")]
    async fn missing_is_404_alone() {
        assert_response(&server().get("/invalid").await, Expected::Missing);
    }
}
