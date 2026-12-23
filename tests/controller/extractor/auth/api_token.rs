use loco_rs::{config::AuthStrategy, prelude::*, tests_cfg};
use serde::{Deserialize, Serialize};

use crate::infra_cfg;

#[derive(Debug, Deserialize, Serialize)]
pub struct TestUserResponse {
    pub pid: String,
    pub user_id: i32,
    pub user_email: String,
}

// Mock user struct for testing the api_key strategy
#[derive(Debug, Clone)]
struct TestUser {
    id: i32,
    email: String,
}

#[async_trait::async_trait]
impl SessionUser for TestUser {
    async fn find_by_session_id(_ctx: &AppContext, pid: &str) -> Result<Option<Self>> {
        // Simple mock: return user if pid matches, otherwise not found
        if pid == "test_pid_123" {
            Ok(Some(Self {
                id: 1,
                email: "test@example.com".to_string(),
            }))
        } else {
            Ok(None)
        }
    }

    async fn find_by_api_key(_ctx: &AppContext, api_key: &str) -> Result<Option<Self>> {
        // Simple mock: return user if api_key matches, otherwise not found
        if api_key == "test_api_key_123" {
            Ok(Some(Self {
                id: 1,
                email: "test@example.com".to_string(),
            }))
        } else {
            Ok(None)
        }
    }
}

async fn ctx() -> AppContext {
    let mut ctx = tests_cfg::app::get_app_context().await;
    ctx.config.auth = Some(loco_rs::config::Auth {
        strategies: Some(vec![AuthStrategy::ApiKey]),
        ..Default::default()
    });
    ctx
}

// Test handler for the api_key strategy
async fn api_token_handler(CurrentUser(user): CurrentUser<TestUser>) -> Result<Response> {
    format::json(TestUserResponse {
        pid: String::new(), // API tokens don't have PIDs
        user_id: user.id,
        user_email: user.email,
    })
}

// Test the api_key strategy with valid API key
#[tokio::test]
async fn can_extract_api_token_valid() {
    let ctx = ctx().await;

    let port = get_available_port().await;
    let handle =
        infra_cfg::server::start_with_route(ctx, "/", get(api_token_handler), Some(port)).await;

    let client = reqwest::Client::new();
    let res = client
        .get(get_base_url_port(port))
        .header("Authorization", "Bearer test_api_key_123")
        .send()
        .await
        .expect("Valid response");

    assert_eq!(res.status(), 200);

    let body: TestUserResponse = res.json().await.expect("Valid JSON response");
    assert_eq!(body.pid, ""); // API tokens don't have PIDs
    assert_eq!(body.user_id, 1);
    assert_eq!(body.user_email, "test@example.com");

    handle.abort();
}

// Test the api_key strategy with invalid API key
#[tokio::test]
async fn can_handle_api_token_invalid() {
    let ctx = ctx().await;

    let port = get_available_port().await;
    let handle =
        infra_cfg::server::start_with_route(ctx, "/", get(api_token_handler), Some(port)).await;

    let client = reqwest::Client::new();
    let res = client
        .get(get_base_url_port(port))
        .header("Authorization", "Bearer invalid_api_key")
        .send()
        .await
        .expect("Valid response");

    assert_eq!(res.status(), 401);

    handle.abort();
}

// Test the api_key strategy with missing Authorization header
#[tokio::test]
async fn can_handle_api_token_missing() {
    let ctx = ctx().await;

    let port = get_available_port().await;
    let handle =
        infra_cfg::server::start_with_route(ctx, "/", get(api_token_handler), Some(port)).await;

    let client = reqwest::Client::new();
    let res = client
        .get(get_base_url_port(port))
        .send()
        .await
        .expect("Valid response");

    assert_eq!(res.status(), 401);

    handle.abort();
}

// Test response serialization
#[tokio::test]
async fn test_user_response_serialization() {
    let response = TestUserResponse {
        pid: "test_pid".to_string(),
        user_id: 1,
        user_email: "test@example.com".to_string(),
    };

    let json = serde_json::to_string(&response).expect("Should serialize");
    let deserialized: TestUserResponse = serde_json::from_str(&json).expect("Should deserialize");

    assert_eq!(response.pid, deserialized.pid);
    assert_eq!(response.user_id, deserialized.user_id);
    assert_eq!(response.user_email, deserialized.user_email);
}
