use std::{collections::BTreeMap, path::PathBuf};

use axum::http::StatusCode;
use insta::assert_debug_snapshot;
use loco_rs::{controller::middleware, prelude::*, tests_cfg};
use rstest::rstest;

use crate::infra_cfg;

macro_rules! configure_insta {
    ($($expr:expr_2021),*) => {
        let mut settings = insta::Settings::clone_current();
        settings.set_prepend_module_to_snapshot(false);
        settings.set_snapshot_suffix("middlewares");
        let _guard = settings.bind_to_scope();
    };
}

#[rstest]
#[case(true)]
#[case(false)]
#[tokio::test]
async fn panic(#[case] enable: bool) {
    configure_insta!();

    #[allow(clippy::items_after_statements)]
    async fn action() -> Result<Response> {
        panic!("panic!")
    }

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.server.middlewares.catch_panic =
        Some(middleware::catch_panic::CatchPanic { enable });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;
    let res = reqwest::get(get_base_url_port(port)).await;

    if enable {
        let res = res.expect("valid response");
        assert_debug_snapshot!(
            "panic".to_string(),
            (res.status().to_string(), res.text().await)
        );
    } else {
        assert!(res.is_err());
    }

    handle.abort();
}

#[rstest]
#[case(true)]
#[case(false)]
#[tokio::test]
async fn etag(#[case] enable: bool) {
    async fn action() -> Result<Response> {
        format::render().etag("loco-etag")?.text("content")
    }

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    ctx.config.server.middlewares.etag = Some(middleware::etag::Etag { enable });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::Client::new()
        .get(get_base_url_port(port))
        .header("if-none-match", "loco-etag")
        .send()
        .await
        .expect("response");

    if enable {
        assert_eq!(res.status(), StatusCode::NOT_MODIFIED);
    } else {
        assert_eq!(res.status(), StatusCode::OK);
    }

    handle.abort();
}

/// A 304 is still a response to a request that may carry a rotated session or
/// remember-me cookie; dropping `Set-Cookie` there loses the rotation.
#[tokio::test]
async fn etag_not_modified_keeps_set_cookie() {
    async fn action() -> Result<Response> {
        let mut res = format::render().etag("loco-etag")?.text("content")?;
        res.headers_mut().append(
            axum::http::header::SET_COOKIE,
            "a=1; Path=/".parse().unwrap(),
        );
        res.headers_mut().append(
            axum::http::header::SET_COOKIE,
            "b=2; Path=/".parse().unwrap(),
        );
        Ok(res)
    }

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.server.middlewares.etag = Some(middleware::etag::Etag { enable: true });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::Client::new()
        .get(get_base_url_port(port))
        .header("if-none-match", "loco-etag")
        .send()
        .await
        .expect("response");

    assert_eq!(res.status(), StatusCode::NOT_MODIFIED);
    let cookies: Vec<_> = res
        .headers()
        .get_all("set-cookie")
        .iter()
        .map(|v| v.to_str().unwrap().to_string())
        .collect();
    assert_eq!(cookies, ["a=1; Path=/", "b=2; Path=/"]);

    handle.abort();
}

/// A 304 that sets a cookie is private; an existing `private`/`no-store` stays.
#[rstest]
#[case(None, "private")]
#[case(Some("max-age=60"), "max-age=60, private")]
#[case(Some("no-store"), "no-store")]
#[case(Some("private, max-age=5"), "private, max-age=5")]
#[tokio::test]
async fn etag_not_modified_with_a_cookie_is_private(
    #[case] cache_control: Option<&'static str>,
    #[case] expected: &str,
) {
    let action = move || async move {
        let mut res = format::render().etag("loco-etag")?.text("content")?;
        res.headers_mut().append(
            axum::http::header::SET_COOKIE,
            "a=1; Path=/".parse().unwrap(),
        );
        if let Some(v) = cache_control {
            res.headers_mut()
                .insert(axum::http::header::CACHE_CONTROL, v.parse().unwrap());
        }
        Ok::<_, loco_rs::Error>(res)
    };

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.server.middlewares.etag = Some(middleware::etag::Etag { enable: true });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::Client::new()
        .get(get_base_url_port(port))
        .header("if-none-match", "loco-etag")
        .send()
        .await
        .expect("response");

    assert_eq!(res.status(), StatusCode::NOT_MODIFIED);
    assert_eq!(res.headers()["cache-control"], expected);

    handle.abort();
}

#[rstest]
// Enabled with the default `RightmostXForwardedFor` source: the rightmost
// (last) value of `X-Forwarded-For` is taken verbatim, with **no**
// trusted-proxy CIDR skipping (that behavior no longer exists) — so the
// last hop (`192.1.1.1` here) wins, even though the old middleware would
// have treated it as a trusted proxy and skipped it.
#[case(true, None, "remote: 192.1.1.1")]
// Configuring an alternative source picks a different header entirely.
#[case(
    true,
    Some(middleware::remote_ip::ClientIpSource::XRealIp),
    "remote: 9.9.9.9"
)]
// Disabled: no `ClientIpSource` extension is inserted into the router at
// all, so the extractor resolves to `RemoteIP::None`.
#[case(false, None, "--")]
#[tokio::test]
async fn remote_ip(
    #[case] enable: bool,
    #[case] source: Option<middleware::remote_ip::ClientIpSource>,
    #[case] expected: &str,
) {
    #[allow(clippy::items_after_statements)]
    async fn action(remote_ip: RemoteIP) -> Result<Response> {
        format::text(&remote_ip.to_string())
    }

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    let mut middleware_config = middleware::remote_ip::RemoteIpMiddleware {
        enable,
        ..Default::default()
    };
    if let Some(source) = source {
        middleware_config.source = source;
    }
    ctx.config.server.middlewares.remote_ip = Some(middleware_config);

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::Client::new()
        .get(get_base_url_port(port))
        .header(
            "x-forwarded-for",
            reqwest::header::HeaderValue::from_static("51.50.51.50,192.1.1.1"),
        )
        .header(
            "x-real-ip",
            reqwest::header::HeaderValue::from_static("9.9.9.9"),
        )
        .send()
        .await
        .expect("response");

    assert_eq!(res.text().await.expect("string"), expected.to_string());

    handle.abort();
}

#[rstest]
#[case(true)]
#[case(false)]
#[tokio::test]
async fn timeout(#[case] enable: bool) {
    #[allow(clippy::items_after_statements)]
    async fn action() -> Result<Response> {
        tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
        format::render().text("loco")
    }

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    ctx.config.server.middlewares.timeout_request =
        Some(middleware::timeout::TimeOut { enable, timeout: 2 });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::get(get_base_url_port(port))
        .await
        .expect("response");

    if enable {
        assert_eq!(res.status(), StatusCode::REQUEST_TIMEOUT);
    } else {
        assert_eq!(res.status(), StatusCode::OK);
    }

    handle.abort();
}

#[rstest]
#[case(true, "default", None, None, None)]
#[case(true, "with_allow_headers", Some(vec!["token".to_string(), "user".to_string()]), None, None)]
#[case(true, "with_allow_methods", None, Some(vec!["post".to_string(), "get".to_string()]), None)]
#[case(true, "with_max_age", None, None, Some(20))]
#[case(false, "disabled", None, None, None)]
#[tokio::test]
async fn cors(
    #[case] enable: bool,
    #[case] test_name: &str,
    #[case] allow_headers: Option<Vec<String>>,
    #[case] allow_methods: Option<Vec<String>>,
    #[case] max_age: Option<u64>,
) {
    use loco_rs::controller::middleware::cors::Cors;

    configure_insta!();

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    let mut middleware = Cors {
        enable,
        allow_origins: vec!["*".to_string()],
        ..Default::default()
    };

    if let Some(allow_headers) = allow_headers {
        middleware.allow_headers = allow_headers;
    }
    if let Some(allow_methods) = allow_methods {
        middleware.allow_methods = allow_methods;
    }
    middleware.max_age = max_age;

    ctx.config.server.middlewares.cors = Some(middleware);

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_ctx(ctx, Some(port)).await;

    let res = reqwest::Client::new()
        .request(reqwest::Method::OPTIONS, get_base_url_port(port))
        .send()
        .await
        .expect("valid response");

    assert_debug_snapshot!(
        format!("cors_[{test_name}]"),
        (
            format!(
                "access-control-allow-origin: {:?}",
                res.headers().get("access-control-allow-origin")
            ),
            format!("vary: {:?}", res.headers().get("vary")),
            format!(
                "access-control-allow-methods: {:?}",
                res.headers().get("access-control-allow-methods")
            ),
            format!(
                "access-control-allow-headers: {:?}",
                res.headers().get("access-control-allow-headers")
            ),
            format!("allow: {:?}", res.headers().get("allow")),
        )
    );

    handle.abort();
}

#[rstest]
#[case(middleware::limit_payload::DefaultBodyLimitKind::Limit(0x1B))]
#[case(middleware::limit_payload::DefaultBodyLimitKind::Disable)]
#[tokio::test]
async fn limit_payload(#[case] limit: middleware::limit_payload::DefaultBodyLimitKind) {
    configure_insta!();

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    ctx.config.server.middlewares.limit_payload =
        Some(middleware::limit_payload::LimitPayload { body_limit: limit });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_ctx(ctx, Some(port)).await;

    let res = reqwest::Client::new()
        .request(reqwest::Method::POST, get_base_url_port(port))
        .body("send body".repeat(100))
        .send()
        .await
        .expect("valid response");

    match limit {
        middleware::limit_payload::DefaultBodyLimitKind::Disable => {
            assert_eq!(res.status(), StatusCode::OK);
        }
        middleware::limit_payload::DefaultBodyLimitKind::Limit(_) => {
            assert_eq!(res.status(), StatusCode::PAYLOAD_TOO_LARGE);
        }
    }

    handle.abort();
}

// Serves files from disk, which an `embedded-assets` build does not; the gate runs it without.
#[cfg(not(feature = "embedded-assets"))]
#[tokio::test]
async fn static_assets() {
    configure_insta!();

    let base_static_assets_path = PathBuf::from("assets").join("static");
    let static_asset_path = tree_fs::TreeBuilder::default()
        .drop(true)
        .add(
            base_static_assets_path.join("404.html"),
            "<h1>404 not found</h1>",
        )
        .add(
            base_static_assets_path.join("static.html"),
            "<h1>static content</h1>",
        )
        .create()
        .expect("create static tree file");

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    let base_static_path = static_asset_path.root.join(base_static_assets_path);
    ctx.config.server.middlewares.static_assets = Some(middleware::static_assets::StaticAssets {
        enable: true,
        must_exist: true,
        folder: middleware::static_assets::FolderConfig {
            uri: "/static".to_string(),
            path: base_static_path.clone(),
        },
        fallback: base_static_path.join("404.html"),
        precompressed: false,
        cache_control: Some("max-age=60".to_string()),
    });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_ctx(ctx, Some(port)).await;

    let get_static_html = reqwest::get(format!("{}static/static.html", get_base_url_port(port)))
        .await
        .expect("valid response");

    assert_eq!(get_static_html.headers()["cache-control"], "max-age=60");
    assert_eq!(
        get_static_html.text().await.expect("text response"),
        "<h1>static content</h1>".to_string()
    );

    let get_fallback = reqwest::get(format!("{}static/logo.png", get_base_url_port(port)))
        .await
        .expect("valid response");

    assert_eq!(get_fallback.status(), StatusCode::NOT_FOUND);
    // The file may exist after the next deploy.
    assert!(!get_fallback.headers().contains_key("cache-control"));
    assert_eq!(
        get_fallback.text().await.expect("text response"),
        "<h1>404 not found</h1>".to_string()
    );

    // Asking for no compression asks for the same files.
    let client = reqwest::Client::new();
    for (path, status) in [
        ("static.html", StatusCode::OK),
        ("static.html.x", StatusCode::NOT_FOUND),
        ("..x", StatusCode::NOT_FOUND),
        ("..%5cx", StatusCode::NOT_FOUND),
        ("...x", StatusCode::NOT_FOUND),
    ] {
        let answer = client
            .get(format!("{}static/{path}", get_base_url_port(port)))
            .header("accept-encoding", "gzip, identity")
            .send()
            .await
            .expect("valid response");
        assert_eq!(answer.status(), status, "{path}");
        answer.text().await.expect("a whole body");
    }

    // No file can have these names.
    for path in ["a".repeat(300), "a/".repeat(3000), "%00".to_string()] {
        let url = format!("{}static/{path}", get_base_url_port(port));
        for request in [client.get(&url), client.head(&url)] {
            let answer = request.send().await.expect("valid response");
            assert_eq!(answer.status(), StatusCode::NOT_FOUND, "{path}");
        }
    }

    handle.abort();
}

/// `static` with an `index.html` fallback serves a single-page app: its
/// client routes are pages, a file that is not there is still missing.
// Serves files from disk, which an `embedded-assets` build does not; the gate runs it without.
#[cfg(not(feature = "embedded-assets"))]
#[tokio::test]
async fn static_assets_with_an_index_fallback() {
    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("dist/index.html", "<h1>shell</h1>")
        .create()
        .expect("create static tree file");
    let dist = tree.root.join("dist");

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.server.middlewares.static_assets = Some(middleware::static_assets::StaticAssets {
        enable: true,
        folder: middleware::static_assets::FolderConfig {
            uri: "/app".to_string(),
            path: dist.clone(),
        },
        fallback: dist.join("index.html"),
        ..Default::default()
    });
    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_ctx(ctx, Some(port)).await;

    for (path, status) in [
        ("app/posts/42", StatusCode::OK),
        ("app/assets/missing.js", StatusCode::NOT_FOUND),
    ] {
        let res = reqwest::Client::new()
            .get(format!("{}{path}", get_base_url_port(port)))
            .header("if-modified-since", "Fri, 01 Jan 2100 00:00:00 GMT")
            .header("if-none-match", "\"other\"")
            .send()
            .await
            .expect("valid response");
        assert_eq!(res.status(), status, "{path}");
    }

    handle.abort();
}

/// An SPA mounted at `/app` works next to the app's own routes: built files
/// get an immutable cache, client-side routes get `index.html` with
/// `no-cache`, and a missing asset is a real 404.
#[tokio::test]
async fn spa() {
    async fn action() -> Result<Response> {
        format::json("api")
    }

    let tree = tree_fs::TreeBuilder::default()
        .drop(true)
        .add("frontend/dist/index.html", "<h1>shell</h1>")
        .add("frontend/dist/assets/app-abc123.js", "console.log(1)")
        .create()
        .expect("create build folder");

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.server.middlewares.spa = Some(middleware::spa::Spa {
        enable: true,
        uri: "/app".to_string(),
        path: tree.root.join("frontend").join("dist"),
        ..Default::default()
    });

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/api", get(action), Some(port)).await;
    let base = get_base_url_port(port);

    let res = reqwest::get(format!("{base}app/assets/app-abc123.js"))
        .await
        .expect("valid response");
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["cache-control"], middleware::spa::IMMUTABLE);

    let res = reqwest::get(format!("{base}app/posts/42"))
        .await
        .expect("valid response");
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["cache-control"], middleware::spa::NO_CACHE);
    assert_eq!(res.text().await.expect("text response"), "<h1>shell</h1>");

    let res = reqwest::get(format!("{base}app/assets/missing.js"))
        .await
        .expect("valid response");
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    let res = reqwest::get(format!("{base}api"))
        .await
        .expect("valid response");
    assert_eq!(res.text().await.expect("text response"), "\"api\"");

    handle.abort();
}

#[rstest]
#[case(None, None)]
#[case(Some("empty".to_string()), None)]
#[case(Some("github".to_string()), Some(BTreeMap::from([(
        "Content-Security-Policy".to_string(),
        "default-src 'self' https".to_string(),
    )])))]
#[tokio::test]
async fn secure_headers(
    #[case] preset: Option<String>,
    #[case] overrides: Option<BTreeMap<String, String>>,
) {
    configure_insta!();

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    ctx.config.server.middlewares.secure_headers = Some(
        loco_rs::controller::middleware::secure_headers::SecureHeader {
            enable: true,
            preset: preset.clone().unwrap_or_else(|| "github".to_string()),
            overrides: overrides.clone(),
        },
    );

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_ctx(ctx, Some(port)).await;

    let res = reqwest::Client::new()
        .request(reqwest::Method::POST, get_base_url_port(port))
        .send()
        .await
        .expect("response");

    let policy = res.headers().get("content-security-policy");
    let overrides_str = overrides.map_or("none".to_string(), |k| {
        k.keys()
            .map(std::string::ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    });
    assert_debug_snapshot!(
        format!(
            "secure_headers_[{}]_overrides[{}]",
            preset.unwrap_or_else(|| "none".to_string()),
            overrides_str
        ),
        policy
    );

    handle.abort();
}

#[rstest]
#[case(None, false, None)]
#[case(Some(StatusCode::BAD_REQUEST), false, None)]
#[case(None, true, None)]
#[case(Some(StatusCode::GONE), true, None)]
#[case(None, false, Some("text fallback response".to_string()))]
#[tokio::test]
async fn fallback(
    #[case] code: Option<StatusCode>,
    #[case] file: bool,
    #[case] not_found: Option<String>,
) {
    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    let maybe_file = if file {
        Some(
            tree_fs::TreeBuilder::default()
                .drop(true)
                .add(
                    PathBuf::from("static_content.html"),
                    "<h1>fallback response</h1>",
                )
                .create()
                .unwrap(),
        )
    } else {
        None
    };

    let mut fallback_config = middleware::fallback::Fallback {
        enable: true,
        file: maybe_file.as_ref().map(|tree_fs| {
            tree_fs
                .root
                .join("static_content.html")
                .display()
                .to_string()
        }),
        not_found: not_found.clone(),
        ..Default::default()
    };

    if let Some(code) = code {
        fallback_config.code = code;
    };

    ctx.config.server.middlewares.fallback = Some(fallback_config);

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_ctx(ctx, Some(port)).await;

    let res = reqwest::get(format!("{}not-found", get_base_url_port(port)))
        .await
        .expect("valid response");

    // A file fallback answers with the configured code too, not the 200
    // that serving a found file would give.
    assert_eq!(res.status(), code.unwrap_or(StatusCode::NOT_FOUND));
    assert_eq!(res.headers()["x-frame-options"], "SAMEORIGIN");
    assert_eq!(res.headers()["x-content-type-options"], "nosniff");
    if maybe_file.is_some() {
        assert_eq!(res.headers()["content-type"], "text/html");
    }

    let response_text = res.text().await.expect("response text");
    if maybe_file.is_some() {
        assert_eq!(response_text, "<h1>fallback response</h1>".to_string());
    }

    if let Some(not_found_text) = not_found {
        assert_eq!(response_text, not_found_text);
    }

    handle.abort();
}

#[rstest]
#[case(None)]
#[case(Some("custom".to_string()))]
#[tokio::test]
async fn powered_by_header(#[case] ident: Option<String>) {
    configure_insta!();

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;

    ctx.config.server.ident.clone_from(&ident);

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_ctx(ctx, Some(port)).await;

    let res = reqwest::get(get_base_url_port(port))
        .await
        .expect("valid response");

    let header_value = res.headers().get("x-powered-by").expect("exists header");
    if let Some(ident_str) = ident {
        assert_eq!(header_value.to_str().expect("value"), ident_str);
    } else {
        assert_eq!(header_value.to_str().expect("value"), "loco.rs");
    }

    handle.abort();
}

#[tokio::test]
// `Result<Response>` uses the framework's large public `Error`; closures cannot be re-typed.
#[allow(clippy::result_large_err)]
async fn respond_to_json_paths() {
    async fn action(Format(respond_to): Format) -> Result<Response> {
        format::respond_to(&respond_to)
            .html(|| format::html("<p>post</p>"))
            .json(|| format::json(serde_json::json!({ "id": 1 })))
            .render()
    }

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.server.middlewares.respond_to = Some(middleware::respond_to::Config {
        enable: true,
        prefix: Some("/api".to_string()),
        extension: true,
        sign_in_path: None,
    });

    let port = get_available_port().await;
    let handle =
        infra_cfg::server::start_with_route(ctx, "/posts/{id}", get(action), Some(port)).await;
    let base = get_base_url_port(port);
    let client = reqwest::Client::new();
    let fetch = |path: &str| {
        client
            .get(format!("{base}{}", path.trim_start_matches('/')))
            .header("accept", "text/html")
            .send()
    };

    let res = fetch("/posts/1").await.expect("response");
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers().contains_key("x-powered-by"));
    assert_eq!(res.text().await.expect("body"), "<p>post</p>");

    for path in ["/posts/1.json", "/api/posts/1"] {
        let res = fetch(path).await.expect("response");
        assert_eq!(res.status(), StatusCode::OK, "{path}");
        assert_eq!(res.text().await.expect("body"), r#"{"id":1}"#, "{path}");
    }

    // The fallback page for a missing route comes back as JSON.
    let res = fetch("/api/nope").await.expect("response");
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(res.text().await.expect("body"), r#"{"error":"not_found"}"#);

    handle.abort();
}

/// A load balancer calls the health checks by address, so they answer whatever
/// the `Host` header names.
#[tokio::test]
async fn health_checks_answer_any_host() {
    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.server.hosts = Some(vec!["example.com".to_string()]);

    let boot = loco_rs::boot::run_app::<tests_cfg::db::AppHook>(
        &loco_rs::boot::StartMode::ServerOnly,
        ctx,
    )
    .await
    .expect("boot");
    let port = get_available_port().await;
    let handle = infra_cfg::server::start_from_boot(boot, Some(port)).await;
    let base = get_base_url_port(port);
    let client = reqwest::Client::new();
    let status = async |path: &str, forwarded: Option<&str>| {
        let mut req = client
            .get(format!("{base}{path}"))
            .header("host", "10.0.0.7:3000");
        if let Some(host) = forwarded {
            req = req.header("x-forwarded-host", host);
        }
        req.send().await.expect("response").status()
    };

    for path in ["_ping", "_health", "_readiness", "up"] {
        for forwarded in [None, Some("evil.net")] {
            let status = status(path, forwarded).await;
            assert_eq!(status, StatusCode::OK, "{path} {forwarded:?}");
        }
    }
    for path in ["", "upstream"] {
        assert_eq!(status(path, None).await, StatusCode::FORBIDDEN, "{path}");
    }

    handle.abort();
}
