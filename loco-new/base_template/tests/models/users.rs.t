use chrono::{offset::Local, Duration};
use insta::assert_debug_snapshot;
use loco_rs::orm::Required;
use loco_rs::prelude::{orm, Authenticable, ModelError};
use loco_rs::testing::prelude::*;
use {{settings.module_name}}::{
    app::App,
    models::users::{self, RegisterParams, User},
};
use serial_test::serial;

macro_rules! configure_insta {
    ($($expr:expr),*) => {
        let mut settings = insta::Settings::clone_current();
        settings.set_prepend_module_to_snapshot(false);
        settings.set_snapshot_suffix("users");
        let _guard = settings.bind_to_scope();
    };
}

#[tokio::test]
#[serial]
async fn test_can_validate_model() {
    configure_insta!();

    let _boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");

    // The remaining required columns are not set: `validate()` checks only the declared rules, without writing.
    let res = User::new()
        .set(User::name, "1")
        .set(User::email, "invalid-email")
        .validate();

    // `Error::Validation` carries a typed `ValidationErrors`; snapshot its `(field, message)` pairs.
    let errors = res.expect_err("the name and the email are invalid");
    assert_debug_snapshot!(errors.iter().collect::<Vec<_>>());
}

#[tokio::test]
#[serial]
async fn can_create_with_password() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");

    let params = RegisterParams {
        email: "test@framework.com".to_string(),
        password: "1234".to_string(),
        name: "framework".to_string(),
    };

    let user = User::create_with_password(&params, &boot.app_context.db)
        .await
        .expect("a user should be created");

    // Snapshot only the fields this test is about, never the whole `Model`.
    // A whole-model snapshot encodes every column, so adding one field to
    // `users` — the first thing most apps do — fails every such test at once
    // and buries the one real change in a pile of mechanical re-blessing.
    // Anything the snapshot does not cover, assert directly:
    assert_ne!(
        user.password, params.password,
        "the password must be stored hashed, never in the clear"
    );
    assert_debug_snapshot!((user.email, user.name));
}
#[tokio::test]
#[serial]
async fn handle_create_with_password_with_duplicate() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");
    seed::<App>(&boot.app_context)
        .await
        .expect("Failed to seed database");

    let new_user = User::create_with_password(
        &RegisterParams {
            email: "user1@example.com".to_string(),
            password: "1234".to_string(),
            name: "framework".to_string(),
        },
        &boot.app_context.db,
    )
    .await;

    assert_debug_snapshot!(new_user);
}

#[tokio::test]
#[serial]
async fn can_find_by_email() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");
    seed::<App>(&boot.app_context)
        .await
        .expect("Failed to seed database");

    // `ModelError::from` maps a missing row to `Err(EntityNotFound)`.
    let existing_user = User::find_by_email("user1@example.com", &boot.app_context.db)
        .await
        .required()
        .map_err(ModelError::from);
    let non_existing_user_results =
        User::find_by_email("un@existing-email.com", &boot.app_context.db)
            .await
            .required()
            .map_err(ModelError::from);

    // Narrowed on purpose — see `can_create_with_password` above.
    assert_debug_snapshot!(existing_user.map(|user| (user.email, user.name)));
    assert_debug_snapshot!(non_existing_user_results.map(|user| (user.email, user.name)));
}

#[tokio::test]
#[serial]
async fn can_find_by_pid() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");
    seed::<App>(&boot.app_context)
        .await
        .expect("Failed to seed database");

    let existing_user =
        User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db).await;
    let non_existing_user_results =
        User::find_by_pid("23232323-2323-2323-2323-232323232323", &boot.app_context.db).await;

    // Narrowed on purpose — see `can_create_with_password` above.
    assert_debug_snapshot!(existing_user.map(|user| (user.pid, user.email)));
    assert_debug_snapshot!(non_existing_user_results.map(|user| (user.pid, user.email)));
}

#[tokio::test]
#[serial]
async fn can_verification_token() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");
    seed::<App>(&boot.app_context)
        .await
        .expect("Failed to seed database");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID");

    assert!(
        user.email_verification_sent_at.is_none(),
        "Expected no email verification sent timestamp"
    );
    assert!(
        user.email_verification_token.is_none(),
        "Expected no email verification token"
    );

    let result = user.set_email_verification_sent(&boot.app_context.db).await;

    assert!(result.is_ok(), "Failed to set email verification sent");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID after setting verification sent");

    assert!(
        user.email_verification_sent_at.is_some(),
        "Expected email verification sent timestamp to be present"
    );
    assert!(
        user.email_verification_token.is_some(),
        "Expected email verification token to be present"
    );
}

#[tokio::test]
#[serial]
async fn can_set_forgot_password_sent() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");
    seed::<App>(&boot.app_context)
        .await
        .expect("Failed to seed database");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID");

    assert!(
        user.reset_sent_at.is_none(),
        "Expected no reset sent timestamp"
    );
    assert!(user.reset_token.is_none(), "Expected no reset token");

    let result = user.set_forgot_password_sent(&boot.app_context.db).await;

    assert!(result.is_ok(), "Failed to set forgot password sent");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID after setting forgot password sent");

    assert!(
        user.reset_sent_at.is_some(),
        "Expected reset sent timestamp to be present"
    );
    assert!(
        user.reset_token.is_some(),
        "Expected reset token to be present"
    );
}

#[tokio::test]
#[serial]
async fn can_verified() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");
    seed::<App>(&boot.app_context)
        .await
        .expect("Failed to seed database");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID");

    assert!(
        user.email_verified_at.is_none(),
        "Expected email to be unverified"
    );

    let result = user.verified(&boot.app_context.db).await;

    assert!(result.is_ok(), "Failed to mark email as verified");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID after verification");

    assert!(
        user.email_verified_at.is_some(),
        "Expected email to be verified"
    );
}

#[tokio::test]
#[serial]
async fn can_reset_password() {
    configure_insta!();

    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");
    seed::<App>(&boot.app_context)
        .await
        .expect("Failed to seed database");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID");

    assert!(
        user.verify_password("12341234"),
        "Password verification failed for original password"
    );

    let result = user
        .clone()
        .reset_password("new-password", &boot.app_context.db)
        .await;

    assert!(result.is_ok(), "Failed to reset password");

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .expect("Failed to find user by PID after password reset");

    assert!(
        user.verify_password("new-password"),
        "Password verification failed for new password"
    );
}

#[tokio::test]
#[serial]
async fn magic_link() {
    let boot = crate::support::boot_test().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();

    let user = User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
        .await
        .unwrap();

    assert!(
        user.magic_link_token.is_none(),
        "Magic link token should be initially unset"
    );
    assert!(
        user.magic_link_expiration.is_none(),
        "Magic link expiration should be initially unset"
    );

    let create_result = user.create_magic_link(&boot.app_context.db).await;

    assert!(
        create_result.is_ok(),
        "Failed to create magic link: {:?}",
        create_result.unwrap_err()
    );

    let updated_user =
        User::find_by_pid("11111111-1111-1111-1111-111111111111", &boot.app_context.db)
            .await
            .expect("Failed to refetch user after magic link creation");

    assert!(
        updated_user.magic_link_token.is_some(),
        "Magic link token should be set after creation"
    );

    let magic_link_token = updated_user.magic_link_token.unwrap();
    assert_eq!(
        magic_link_token.len(),
        users::MAGIC_LINK_LENGTH as usize,
        "Magic link token length does not match expected length"
    );

    assert!(
        updated_user.magic_link_expiration.is_some(),
        "Magic link expiration should be set after creation"
    );

    let now = Local::now();
    let should_expired_at = now + Duration::minutes(users::MAGIC_LINK_EXPIRATION_MIN.into());
    let actual_expiration = updated_user.magic_link_expiration.unwrap();

    assert!(
        actual_expiration >= now,
        "Magic link expiration should be in the future or now"
    );

    assert!(
        actual_expiration <= should_expired_at,
        "Magic link expiration exceeds expected maximum expiration time"
    );
}

#[tokio::test]
#[serial]
async fn unique_email_is_validated_by_the_model() {
    let boot = crate::support::boot_test().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();

    // `create_with_password` checks first and answers `EntityAlreadyExists`; the model's own
    // `#[validate(uniqueness)]` is the net under every other writer.
    let res = User::new()
        .set(User::email, "user1@example.com")
        .set(User::password, "x")
        .set(User::api_key, "lo-other")
        .set(User::name, "framework")
        .create().on(&boot.app_context.db)
        .await;

    let errors = match res {
        Err(orm::Error::Validation(errors)) => errors,
        other => panic!("expected a validation error, got {other:?}"),
    };
    assert_eq!(
        errors.on(User::email).collect::<Vec<_>>(),
        ["has already been taken"]
    );
}

#[tokio::test]
#[serial]
async fn can_authenticate_by_api_key_and_claims_key() {
    let boot = crate::support::boot_test().await.unwrap();
    seed::<App>(&boot.app_context).await.unwrap();
    let db = &boot.app_context.db;

    let by_key = User::find_by_api_key("lo-95ec80d7-cb60-4b70-9b4b-9ef74cb88758", db)
        .await
        .unwrap();
    assert_eq!(by_key.email, "user1@example.com");

    let by_pid = User::find_by_claims_key("22222222-2222-2222-2222-222222222222", db)
        .await
        .unwrap();
    assert_eq!(by_pid.email, "user2@example.com");

    let missing = User::find_by_api_key("lo-nope", db).await;
    assert!(matches!(missing, Err(ModelError::EntityNotFound)));
}
