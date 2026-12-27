use insta::{assert_debug_snapshot, with_settings};
use loco_rs::orm::Required;
use loco_rs::testing::prelude::*;
use reference_spa::{app::App, models::user::User};

use super::prepare_data;

// TODO: see how to dedup / extract this to app-local test utils
// not to framework, because that would require a runtime dep on insta
macro_rules! configure_insta {
    ($($expr:expr),*) => {
        let mut settings = insta::Settings::clone_current();
        settings.set_prepend_module_to_snapshot(false);
        settings.set_snapshot_suffix("auth_request");
        let _guard = settings.bind_to_scope();
    };
}

#[tokio::test]
async fn can_register() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let (request, ctx) = (&app.request, &app.ctx);
    app.scope(async {
        let email = "test@loco.com";
        let payload = serde_json::json!({
            "name": "loco",
            "email": email,
            "password": "12341234"
        });

        let response = request.post("/api/auth/register").json(&payload).await;
        assert_eq!(
            response.status_code(),
            200,
            "Register request should succeed"
        );
        let saved_user = User::find_by_email(email)
            .await
            .required()
            .expect("registration should have persisted a user");

        // Snapshot only the fields this test is about, never the whole
        // `Model` — see the note in `tests/models/user.rs`. Anything the
        // snapshot does not cover, assert directly:
        assert!(
            saved_user.email_verification_token.is_some(),
            "registration should issue an email verification token"
        );
        assert!(
            saved_user.email_verified_at.is_none(),
            "a freshly registered user is not verified yet"
        );
        assert_debug_snapshot!((saved_user.email, saved_user.name));

        let deliveries = ctx.mailer.deliveries();
        assert_eq!(deliveries.count, 1, "Exactly one email should be sent");

        // with_settings!({
        //     filters => cleanup_email()
        // }, {
        //     assert_debug_snapshot!(ctx.mailer.deliveries());
        // });
    })
    .await;
}

#[tokio::test]
async fn can_login_with_verify_valid_password() {
    can_login_with_verify("login_with_valid_password", "12341234").await;
}

#[tokio::test]
async fn can_login_with_verify_invalid_password() {
    can_login_with_verify("login_with_invalid_password", "invalid-password").await;
}

async fn can_login_with_verify(test_name: &str, password: &str) {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let email = "test@loco.com";
        let register_payload = serde_json::json!({
            "name": "loco",
            "email": email,
            "password": "12341234"
        });

        //Creating a new user
        let register_response = request
            .post("/api/auth/register")
            .json(&register_payload)
            .await;

        assert_eq!(
            register_response.status_code(),
            200,
            "Register request should succeed"
        );

        let user = User::find_by_email(email).await.required().unwrap();
        let email_verification_token = user
            .email_verification_token
            .expect("Email verification token should be generated");
        request
            .get(&format!("/api/auth/verify/{email_verification_token}"))
            .await;

        //verify user request
        let response = request
            .post("/api/auth/login")
            .json(&serde_json::json!({
                "email": email,
                "password": password
            }))
            .await;

        // Make sure email_verified_at is set
        let user = User::find_by_email(email)
            .await
            .required()
            .expect("Failed to find user by email");

        assert!(
            user.email_verified_at.is_some(),
            "Expected the email to be verified, but it was not. User: {:?}",
            user
        );

        with_settings!({
            filters => cleanup_user_model()
        }, {
            assert_debug_snapshot!(test_name, (response.status_code(), response.text()));
        });
    })
    .await;
}

#[tokio::test]
async fn login_with_un_existing_email() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {

        let login_response = request
            .post("/api/auth/login")
            .json(&serde_json::json!({
                "email": "un_existing@loco.rs",
                "password":  "1234"
            }))
            .await;

        assert_eq!(login_response.status_code(), 401, "Login request should return 401");
        login_response.assert_json(&serde_json::json!({"error": "unauthorized", "description": "You do not have permission to access this resource"}));
    })
    .await;
}

#[tokio::test]
async fn can_login_without_verify() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let email = "test@loco.com";
        let password = "12341234";
        let register_payload = serde_json::json!({
            "name": "loco",
            "email": email,
            "password": password
        });

        //Creating a new user
        let register_response = request
            .post("/api/auth/register")
            .json(&register_payload)
            .await;

        assert_eq!(
            register_response.status_code(),
            200,
            "Register request should succeed"
        );

        //verify user request
        let login_response = request
            .post("/api/auth/login")
            .json(&serde_json::json!({
                "email": email,
                "password": password
            }))
            .await;

        assert_eq!(
            login_response.status_code(),
            200,
            "Login request should succeed"
        );

        with_settings!({
            filters => cleanup_user_model()
        }, {
            assert_debug_snapshot!(login_response.text());
        });
    })
    .await;
}

#[tokio::test]
async fn invalid_verification_token() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let response = request.get("/api/auth/verify/invalid-token").await;

        assert_eq!(response.status_code(), 401, "Verify request should reject");
    })
    .await;
}

#[tokio::test]
async fn can_reset_password() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let (request, ctx) = (&app.request, &app.ctx);
    app.scope(async {
        let login_data = prepare_data::init_user_login(request).await;

        let forgot_payload = serde_json::json!({
            "email": login_data.user.email,
        });
        let forget_response = request.post("/api/auth/forgot").json(&forgot_payload).await;
        assert_eq!(
            forget_response.status_code(),
            200,
            "Forget request should succeed"
        );

        let user = User::find_by_email(&login_data.user.email)
            .await
            .required()
            .expect("Failed to find user by email");

        assert!(
            user.reset_token.is_some(),
            "Expected reset_token to be set, but it was None. User: {user:?}"
        );
        assert!(
            user.reset_sent_at.is_some(),
            "Expected reset_sent_at to be set, but it was None. User: {user:?}"
        );

        let new_password = "new-password";
        let reset_payload = serde_json::json!({
            "token": user.reset_token,
            "password": new_password,
        });

        let reset_response = request.post("/api/auth/reset").json(&reset_payload).await;
        assert_eq!(
            reset_response.status_code(),
            200,
            "Reset password request should succeed"
        );

        let user = User::find_by_email(&user.email).await.required().unwrap();

        assert!(user.reset_token.is_none());
        assert!(user.reset_sent_at.is_none());

        // The token issued before the reset no longer signs anyone in.
        let (auth_key, auth_value) = prepare_data::auth_header(&login_data.token);
        let response = request
            .get("/api/auth/current")
            .add_header(auth_key, auth_value)
            .await;
        assert_eq!(response.status_code(), 401);

        assert_debug_snapshot!(reset_response.text());

        let login_response = request
            .post("/api/auth/login")
            .json(&serde_json::json!({
                "email": user.email,
                "password": new_password
            }))
            .await;

        assert_eq!(
            login_response.status_code(),
            200,
            "Login request should succeed"
        );

        let deliveries = ctx.mailer.deliveries();
        assert_eq!(deliveries.count, 2, "Exactly one email should be sent");
        // with_settings!({
        //     filters => cleanup_email()
        // }, {
        //     assert_debug_snapshot!(deliveries.messages);
        // });
    })
    .await;
}

#[tokio::test]
async fn cannot_reset_password_with_an_expired_token() {
    let app = boot_test::<App>().await.unwrap();
    let (request, ctx) = (&app.request, &app.ctx);
    app.scope(async {
        let login_data = prepare_data::init_user_login(request).await;

        let forgot_payload = serde_json::json!({
            "email": login_data.user.email,
        });
        let forget_response = request.post("/api/auth/forgot").json(&forgot_payload).await;
        assert_eq!(
            forget_response.status_code(),
            200,
            "Forget request should succeed"
        );

        let user = User::find_by_email(&login_data.user.email)
            .await
            .required()
            .expect("Failed to find user by email");
        assert!(user.reset_token.is_some(), "Expected reset_token to be set");

        // Travel past the reset link's lifetime: no sleeping, no back-dating rows.
        ctx.clock.travel(chrono::Duration::minutes(
            reference_spa::models::user::RESET_TOKEN_EXPIRATION_MIN + 1,
        ));

        let reset_payload = serde_json::json!({
            "token": user.reset_token,
            "password": "new-password",
        });
        let reset_response = request.post("/api/auth/reset").json(&reset_payload).await;
        // The endpoint answers the same either way, so as not to reveal tokens.
        assert_eq!(reset_response.status_code(), 200);

        let user = User::find_by_email(&user.email).await.required().unwrap();
        assert!(
            user.reset_token.is_some(),
            "an expired reset token must not change the password"
        );
        assert!(!user.verify_password("new-password"));
    })
    .await;
}

#[tokio::test]
async fn can_get_current_user() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let user = prepare_data::init_user_login(request).await;

        let (auth_key, auth_value) = prepare_data::auth_header(&user.token);
        let response = request
            .get("/api/auth/current")
            .add_header(auth_key, auth_value)
            .await;

        assert_eq!(
            response.status_code(),
            200,
            "Current request should succeed"
        );

        with_settings!({
            filters => cleanup_user_model()
        }, {
            assert_debug_snapshot!((response.status_code(), response.text()));
        });
    })
    .await;
}

#[tokio::test]
async fn a_signed_out_token_is_refused() {
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let user = prepare_data::init_user_login(request).await;
        let (auth_key, auth_value) = prepare_data::auth_header(&user.token);
        let current = || {
            request
                .get("/api/auth/current")
                .add_header(auth_key.clone(), auth_value.clone())
        };
        assert_eq!(current().await.status_code(), 200);

        let response = request
            .delete("/api/auth/logout")
            .add_header(auth_key.clone(), auth_value.clone())
            .await;
        assert_eq!(response.status_code(), 200, "{}", response.text());
        assert_eq!(current().await.status_code(), 401);

        // Signing out takes a credential.
        let response = request.delete("/api/auth/logout").await;
        assert_eq!(response.status_code(), 401);
    })
    .await;
}

#[tokio::test]
async fn can_auth_with_magic_link() {
    configure_insta!();
    let app = boot_test::<App>().await.unwrap();
    let (request, ctx) = (&app.request, &app.ctx);
    app.scope(async {
        let payload = serde_json::json!({
            "email": "user1@example.com",
        });
        let response = request.post("/api/auth/magic-link").json(&payload).await;
        assert_eq!(
            response.status_code(),
            200,
            "Magic link request should succeed"
        );

        let deliveries = ctx.mailer.deliveries();
        assert_eq!(deliveries.count, 1, "Exactly one email should be sent");

        // let redact_token = format!("[a-zA-Z0-9]{{{}}}", users::MAGIC_LINK_LENGTH);
        // with_settings!({
        //      filters => {
        //          let mut combined_filters = cleanup_email().clone();
        //         combined_filters.extend(vec![(r"(\\r\\n|=\\r\\n)", ""), (redact_token.as_str(), "[REDACT_TOKEN]") ]);
        //         combined_filters
        //     }
        // }, {
        //     assert_debug_snapshot!(deliveries.messages);
        // });

        let user = User::find_by_email("user1@example.com")
            .await
            .required()
            .expect("User should be found");

        let magic_link_token = user
            .magic_link_token
            .expect("Magic link token should be generated");
        let magic_link_response = request
            .get(&format!("/api/auth/magic-link/{magic_link_token}"))
            .await;
        assert_eq!(
            magic_link_response.status_code(),
            200,
            "Magic link authentication should succeed"
        );

        with_settings!({
            filters => cleanup_user_model()
        }, {
            assert_debug_snapshot!(magic_link_response.text());
        });
    })
    .await;
}

#[tokio::test]
async fn can_reject_invalid_email() {
    configure_insta!();
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let invalid_email = "user1@temp-mail.com";
        let payload = serde_json::json!({
            "email": invalid_email,
        });
        let response = request.post("/api/auth/magic-link").json(&payload).await;
        assert_eq!(
            response.status_code(),
            400,
            "Expected request with invalid email '{invalid_email}' to be blocked, but it was allowed."
        );
    })
    .await;
}

#[tokio::test]
async fn can_reject_invalid_magic_link_token() {
    configure_insta!();
    let app = boot_test::<App>().await.unwrap();
    let request = &app.request;
    app.scope(async {
        let magic_link_response = request.get("/api/auth/magic-link/invalid-token").await;
        assert_eq!(
            magic_link_response.status_code(),
            401,
            "Magic link authentication should be rejected"
        );
    })
    .await;
}

#[tokio::test]
async fn can_resend_verification_email() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let (request, ctx) = (&app.request, &app.ctx);
    app.scope(async {
        let email = "test@loco.com";
        let payload = serde_json::json!({
            "name": "loco",
            "email": email,
            "password": "12341234"
        });

        let response = request.post("/api/auth/register").json(&payload).await;
        assert_eq!(
            response.status_code(),
            200,
            "Register request should succeed"
        );

        let resend_payload = serde_json::json!({ "email": email });

        let resend_response = request
            .post("/api/auth/resend-verification-mail")
            .json(&resend_payload)
            .await;

        assert_eq!(
            resend_response.status_code(),
            200,
            "Resend verification email should succeed"
        );

        let deliveries = ctx.mailer.deliveries();

        assert_eq!(
            deliveries.count, 2,
            "Two emails should have been sent: welcome and re-verification"
        );

        let user = User::find_by_email(email)
            .await
            .required()
            .expect("User should exist");

        // Narrowed on purpose — see the note in `tests/models/user.rs`.
        assert!(
            user.email_verification_token.is_some(),
            "resending should leave a verification token on the user"
        );
        assert_debug_snapshot!("resend_verification_user", (user.email, user.name));
    })
    .await;
}

#[tokio::test]
async fn cannot_resend_email_if_already_verified() {
    configure_insta!();

    let app = boot_test::<App>().await.unwrap();
    let (request, ctx) = (&app.request, &app.ctx);
    app.scope(async {
        let email = "verified@loco.com";
        let payload = serde_json::json!({
            "name": "verified",
            "email": email,
            "password": "12341234"
        });

        request.post("/api/auth/register").json(&payload).await;

        // Verify user
        let user = User::find_by_email(email).await.required().unwrap();
        if let Some(token) = user.email_verification_token.clone() {
            request.get(&format!("/api/auth/verify/{token}")).await;
        }

        // Try resending verification email
        let resend_payload = serde_json::json!({ "email": email });

        let resend_response = request
            .post("/api/auth/resend-verification-mail")
            .json(&resend_payload)
            .await;

        assert_eq!(
            resend_response.status_code(),
            200,
            "Should return 200 even if already verified"
        );

        let deliveries = ctx.mailer.deliveries();
        assert_eq!(
            deliveries.count, 1,
            "Only the original welcome email should be sent"
        );
    })
    .await;
}
