//! `Service<T>`, `Db` and `Settings<T>`: the typed extractors over what the
//! app registered on its `AppContext`.
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use axum::extract::FromRequestParts;
use loco_rs::{controller::format, prelude::*, tests_cfg};
use serde::{Deserialize, Deserializer};

use crate::infra_cfg;

#[derive(Debug)]
struct Pricing {
    currency: &'static str,
}

#[tokio::test]
async fn service_present() {
    async fn action(Service(pricing): Service<Arc<Pricing>>) -> Result<Response> {
        format::text(pricing.currency)
    }

    let ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.shared_store
        .insert(Arc::new(Pricing { currency: "EUR" }));

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::get(get_base_url_port(port))
        .await
        .expect("request");
    assert_eq!(res.status(), axum::http::StatusCode::OK);
    assert_eq!(res.text().await.expect("body"), "EUR");

    handle.abort();
}

#[tokio::test]
async fn service_missing_names_type() {
    async fn action(Service(pricing): Service<Arc<Pricing>>) -> Result<Response> {
        format::text(pricing.currency)
    }

    let ctx: AppContext = tests_cfg::app::get_app_context().await;

    // The error (and the log line written from the same message) names the
    // type that was never registered.
    let (mut parts, ()) = axum::http::Request::new(()).into_parts();
    let Err(err) = Service::<Arc<Pricing>>::from_request_parts(&mut parts, &ctx).await else {
        panic!("a service that was never registered must not extract");
    };
    let message = err.to_string();
    assert!(message.contains("Pricing"), "{message}");
    assert!(message.contains("Hooks::after_context"), "{message}");

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::get(get_base_url_port(port))
        .await
        .expect("request");
    assert_eq!(res.status(), axum::http::StatusCode::INTERNAL_SERVER_ERROR);

    handle.abort();
}

#[cfg(feature = "with-db")]
#[tokio::test]
async fn db_extractor() {
    async fn action(State(db): State<loco_rs::orm::Db>) -> Result<Response> {
        db.ping().await?;
        format::text("pong")
    }

    let ctx: AppContext = tests_cfg::app::get_app_context().await;

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    let res = reqwest::get(get_base_url_port(port))
        .await
        .expect("request");
    assert_eq!(res.status(), axum::http::StatusCode::OK);
    assert_eq!(res.text().await.expect("body"), "pong");

    handle.abort();
}

static PARSES: AtomicUsize = AtomicUsize::new(0);

/// Counts how often it is deserialized.
#[derive(Debug)]
struct CountedSettings {
    support_email: String,
}

impl<'de> Deserialize<'de> for CountedSettings {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            support_email: String,
        }
        PARSES.fetch_add(1, Ordering::SeqCst);
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            support_email: raw.support_email,
        })
    }
}

#[tokio::test]
async fn settings_parsed_once() {
    async fn action(Settings(settings): Settings<CountedSettings>) -> Result<Response> {
        format::text(&settings.support_email)
    }

    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.settings = Some(serde_json::json!({ "support_email": "help@example.com" }));

    let port = get_available_port().await;
    let handle = infra_cfg::server::start_with_route(ctx, "/", get(action), Some(port)).await;

    for _ in 0..3 {
        let res = reqwest::get(get_base_url_port(port))
            .await
            .expect("request");
        assert_eq!(res.status(), axum::http::StatusCode::OK);
        assert_eq!(res.text().await.expect("body"), "help@example.com");
    }
    assert_eq!(PARSES.load(Ordering::SeqCst), 1);

    handle.abort();
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct StrictSettings {
    support_email: String,
    trial_days: u32,
}

/// What `Hooks::after_context` calls to fail boot on a bad `settings:` block:
/// the error names the type and the field.
#[tokio::test]
async fn bad_settings_fail_in_after_context() {
    let mut ctx: AppContext = tests_cfg::app::get_app_context().await;
    ctx.config.settings = Some(serde_json::json!({ "support_email": "help@example.com" }));

    let err = ctx
        .settings::<StrictSettings>()
        .expect_err("a missing field must fail");
    let message = err.to_string();
    assert!(message.contains("StrictSettings"), "{message}");
    assert!(message.contains("trial_days"), "{message}");

    // Nothing was cached, so a fixed block parses on the next call.
    ctx.config.settings = Some(serde_json::json!({
        "support_email": "help@example.com",
        "trial_days": 14
    }));
    let settings = ctx.settings::<StrictSettings>().expect("valid block");
    assert_eq!(settings.trial_days, 14);
}
