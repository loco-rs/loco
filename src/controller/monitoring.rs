//! This module contains a base routes related to readiness checks and status
//! reporting. These routes are commonly used to monitor the readiness of the
//! application and its dependencies.

use super::{format, RouteSet};
use crate::config;
use crate::{app::AppContext, Result};
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;
use std::{future::Future, time::Instant};

/// Every path [`draw`] draws. They answer whatever the `Host` header is: a load
/// balancer calls them by address.
pub(crate) const PATHS: [&str; 4] = ["/_readiness", "/_ping", "/_health", "/up"];

/// Represents the health status of the application.
#[derive(Serialize)]
pub struct Health {
    pub ok: bool,
}

/// Check application ping endpoint
///
/// # Errors
/// This function always returns `Ok` with a JSON response indicating the
pub async fn ping() -> Result<Response> {
    format::json(Health { ok: true })
}

/// Check application ping endpoint
///
/// # Errors
/// This function always returns `Ok` with a JSON response indicating the
pub async fn health() -> Result<Response> {
    format::json(Health { ok: true })
}

/// What `/_readiness` answers. Anybody can read it, so a part that fails says
/// only that; the log has the error.
#[derive(Debug, Serialize)]
struct Readiness {
    /// Whether every part answered.
    ok: bool,
    checks: Checks,
}

/// The parts the app is configured with.
#[derive(Debug, Serialize)]
struct Checks {
    #[serde(skip_serializing_if = "Option::is_none")]
    database: Option<Check>,
    #[serde(skip_serializing_if = "Option::is_none")]
    queue: Option<Check>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cache: Option<Check>,
}

#[derive(Debug, Serialize)]
struct Check {
    ok: bool,
    /// How long the part took to answer, to a tenth of a millisecond.
    latency_ms: f64,
}

/// Waits for `ping`, logs its error under `event` and times it.
async fn check<E>(event: &'static str, ping: impl Future<Output = Result<(), E>>) -> Check
where
    E: std::fmt::Display + std::fmt::Debug,
{
    let start = Instant::now();
    let answer = ping.await;
    let latency_ms = (start.elapsed().as_secs_f64() * 10_000.0).round() / 10.0;
    if let Err(error) = &answer {
        tracing::error!(err.msg = %error, err.detail = ?error, "{event}");
    }
    Check {
        ok: answer.is_ok(),
        latency_ms,
    }
}

/// Whether the database, the queue and the cache answer, those the app has.
///
/// 200 when all of them do, else 503. The body has the state and the time of each:
/// `{"ok":true,"checks":{"database":{"ok":true,"latency_ms":0.3}}}`.
///
/// # Errors
/// All errors are logged, and the readiness status is returned as a JSON response.
pub async fn readiness(State(ctx): State<AppContext>) -> (StatusCode, Response) {
    let database = async {
        #[cfg(loco_db)]
        let checked = Some(check("readiness_db_ping_error", ctx.db.ping()).await);
        #[cfg(not(loco_db))]
        let checked = None;
        checked
    };
    let queue = async {
        match &ctx.queue_provider {
            Some(queue) => Some(check("readiness_queue_ping_error", queue.ping()).await),
            None => None,
        }
    };
    let cache = async {
        let answers = match ctx.config.cache {
            config::CacheConfig::InMem(_) => true,
            #[cfg(feature = "redis")]
            config::CacheConfig::Redis(_) => true,
            // It is in the database, which has a check of its own.
            #[cfg(loco_db)]
            config::CacheConfig::Database(_) => false,
            config::CacheConfig::Null => false,
        };
        if answers {
            Some(check("readiness_cache_ping_error", ctx.cache.driver.ping()).await)
        } else {
            None
        }
    };
    let (database, queue, cache) = tokio::join!(database, queue, cache);

    let ok = [&database, &queue, &cache]
        .into_iter()
        .flatten()
        .all(|check| check.ok);
    let status = if ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let checks = Checks {
        database,
        queue,
        cache,
    };
    (
        status,
        format::json(Readiness { ok, checks }).into_response(),
    )
}

/// Put in the shared store once the application has booted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Booted;

/// Rails' `/up`: 200 once the application has booted, 503 until then.
///
/// It checks nothing else; `/_readiness` checks the database, queue and cache.
pub async fn up(State(ctx): State<AppContext>) -> (StatusCode, Response) {
    let ok = ctx.shared_store.contains::<Booted>();
    let status = if ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, format::json(Health { ok }).into_response())
}

/// Draws `/_readiness`, `/_ping`, `/_health` and `/up`. The boot draws them
/// ahead of the app's routes, unless the app has a route at the same path.
pub fn draw(routes: &mut RouteSet) {
    let [readiness_path, ping_path, health_path, up_path] = PATHS;
    routes.get(readiness_path, readiness).name("loco_readiness");
    routes.get(ping_path, ping).name("loco_ping");
    routes.get(health_path, health).name("loco_health");
    routes.get(up_path, up).name("loco_up");
}

#[cfg(test)]
mod tests {
    use axum::routing::get;
    use loco_rs::cache;
    #[cfg(loco_db)]
    use loco_rs::tests_cfg::db::fail_connection;
    use loco_rs::{bgworker, config, controller::monitoring, tests_cfg};
    use serde_json::Value;
    use tower::ServiceExt;

    #[cfg(feature = "redis")]
    use crate::tests_cfg::redis::setup_redis_container;

    #[tokio::test]
    async fn up_is_503_until_booted() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let router = axum::Router::new()
            .route("/up", get(crate::controller::monitoring::up))
            .with_state(ctx.clone());
        let request = || {
            axum::http::Request::builder()
                .uri("/up")
                .body(axum::body::Body::empty())
                .unwrap()
        };

        let response = router.clone().oneshot(request()).await.unwrap();
        assert_eq!(response.status(), 503);

        ctx.shared_store
            .insert(crate::controller::monitoring::Booted);
        let response = router.oneshot(request()).await.unwrap();
        assert_eq!(response.status(), 200);
    }

    #[tokio::test]
    async fn ping_works() {
        let ctx = tests_cfg::app::get_app_context().await;

        // Create a router with the ping route
        let router = axum::Router::new()
            .route("/_ping", get(monitoring::ping))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_ping")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], true);
    }

    #[tokio::test]
    async fn health_works() {
        let ctx = tests_cfg::app::get_app_context().await;

        // Create a router with the health route
        let router = axum::Router::new()
            .route("/_health", get(monitoring::health))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_health")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], true);
    }

    // Needs a build without a database; the gate's `tests` stage has one.
    #[cfg(not(loco_db))]
    #[tokio::test]
    async fn readiness_no_features() {
        let ctx = tests_cfg::app::get_app_context().await;

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], true);
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn readiness_with_db_success() {
        let ctx = tests_cfg::app::get_app_context().await;

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], true);
    }

    #[cfg(loco_db)]
    async fn ready(ctx: crate::app::AppContext) -> (u16, Value) {
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);
        let request = axum::http::Request::builder()
            .uri("/_readiness")
            .body(axum::body::Body::empty())
            .unwrap();
        let response = router.oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    /// Each part with its own state and time, and no more: anybody can read it.
    #[cfg(loco_db)]
    #[tokio::test]
    async fn readiness_names_the_part_that_failed_and_nothing_about_it() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.cache =
            cache::drivers::inmem::new(&loco_rs::config::InMemCacheConfig { max_capacity: 1024 })
                .into();
        ctx.config.cache =
            config::CacheConfig::InMem(loco_rs::config::InMemCacheConfig { max_capacity: 1024 });
        let (status, body) = ready(ctx.clone()).await;
        assert_eq!((status, &body["ok"]), (200, &true.into()), "{body}");
        let checks = body["checks"].as_object().expect("checks");
        assert_eq!(checks.keys().collect::<Vec<_>>(), ["database", "cache"]);
        for check in checks.values() {
            assert_eq!(check["ok"], true, "{body}");
            assert!(check["latency_ms"].as_f64().unwrap() >= 0.0, "{body}");
        }

        ctx.db = fail_connection().await;
        let (status, body) = ready(ctx).await;
        assert_eq!((status, &body["ok"]), (503, &false.into()), "{body}");
        assert_eq!(body["checks"]["database"]["ok"], false, "{body}");
        assert_eq!(body["checks"]["cache"]["ok"], true, "{body}");
        let keys: Vec<_> = body["checks"]["database"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        assert_eq!(keys, ["ok", "latency_ms"]);
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn readiness_with_db_failure() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        ctx.db = fail_connection().await;

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 503);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], false);
    }

    #[tokio::test]
    async fn readiness_with_cache_inmem() {
        let mut ctx = tests_cfg::app::get_app_context().await;

        ctx.cache = cache::drivers::inmem::new(&loco_rs::config::InMemCacheConfig {
            max_capacity: 32 * 1024 * 1024,
        })
        .into();

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], true);
    }

    #[cfg(feature = "redis")]
    #[tokio::test]
    async fn readiness_with_cache_redis_success() {
        let (redis_url, _container) = setup_redis_container().await;
        let mut ctx = tests_cfg::app::get_app_context().await;

        // Create Redis cache driver and assign to ctx.cache
        let redis_cache = cache::drivers::redis::new(&config::RedisCacheConfig {
            uri: redis_url,
            max_size: 10,
        })
        .await
        .expect("Failed to create Redis cache");
        ctx.cache = redis_cache.into();

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], true);
    }

    #[cfg(feature = "redis")]
    #[tokio::test]
    async fn readiness_with_cache_redis_failure() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        let failour_redis_url = "redis://127.0.0.2:0";
        // Force config to Redis to ensure ping path executes, but swap driver to Null (which errors on ping)
        ctx.config.cache = config::CacheConfig::Redis(loco_rs::config::RedisCacheConfig {
            uri: failour_redis_url.to_string(),
            max_size: 10,
        });
        // Create Redis cache driver and assign to ctx.cache
        ctx.cache = cache::drivers::redis::new(&config::RedisCacheConfig {
            uri: failour_redis_url.to_string(),
            max_size: 10,
        })
        .await
        .expect("Failed to create Redis cache")
        .into();

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 503);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], false);
    }

    #[tokio::test]
    async fn readiness_with_queue_not_present() {
        let mut ctx = tests_cfg::app::get_app_context().await;
        // simulate background queue mode with a no-op provider
        ctx.config.workers.mode = config::WorkerMode::BackgroundQueue;
        ctx.queue_provider = Some(std::sync::Arc::new(bgworker::Queue::empty()));

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 200);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], true);
    }

    #[cfg(feature = "redis")]
    #[tokio::test]
    async fn readiness_with_queue_present_failure() {
        let mut ctx = tests_cfg::app::get_app_context().await;

        // Configure Redis queue with invalid URL to trigger failure
        let failure_redis_url = "redis://127.0.0.2:0";
        ctx.config.workers.mode = config::WorkerMode::BackgroundQueue;
        ctx.config.queue = Some(config::QueueConfig::Redis(config::RedisQueueConfig {
            uri: failure_redis_url.to_string(),
            dangerously_flush: false,
            queues: None,
            num_workers: 1,
            reaper: None,
            process: loco_rs::config::WorkerProcessConfig::default(),
            retention: config::RedisRetentionConfig::default(),
        }));

        // Create Redis queue provider directly with failing Redis connection
        ctx.queue_provider = Some(std::sync::Arc::new(
            bgworker::redis::create_provider(
                &config::RedisQueueConfig {
                    uri: failure_redis_url.to_string(),
                    dangerously_flush: false,
                    queues: None,
                    num_workers: 1,
                    reaper: None,
                    process: loco_rs::config::WorkerProcessConfig::default(),
                    retention: config::RedisRetentionConfig::default(),
                },
                std::time::Duration::from_secs(5),
            )
            .await
            .expect("Failed to create Redis queue provider"),
        ));

        // Create a router with the readiness route
        let router = axum::Router::new()
            .route("/_readiness", get(monitoring::readiness))
            .with_state(ctx);

        // Create a request
        let req = axum::http::Request::builder()
            .uri("/_readiness")
            .method("GET")
            .body(axum::body::Body::empty())
            .unwrap();

        // Test the router directly using oneshot
        let response = router.oneshot(req).await.unwrap();
        assert_eq!(response.status(), 503);

        // Get the response body
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let res_json: Value = serde_json::from_slice(&body).expect("Valid JSON response");
        assert_eq!(res_json["ok"], false);
    }
}
