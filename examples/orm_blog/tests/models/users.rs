use loco_rs::{model::ModelError, prelude::*};
use orm_blog::{
    app::App,
    models::users::{RegisterParams, User},
};
use serial_test::serial;

use crate::support::{draft, published, user};

#[tokio::test]
#[serial]
async fn create_hashes_the_password_and_generates_keys() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    assert_ne!(ada.password, "password");
    assert!(ada.verify_password("password"));
    assert!(!ada.verify_password("wrong"));
    assert!(ada.api_key.starts_with("lo-"));
    assert_eq!(
        User::find_by_pid(&ada.pid.to_string(), db)
            .await
            .unwrap()
            .id,
        ada.id
    );
    assert!(User::find_by_email("ada@example.com", db)
        .await
        .unwrap()
        .is_some());
    assert!(User::find_by_email("who@example.com", db)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
#[serial]
async fn email_is_unique_and_name_has_a_length() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    user(db, "Ada").await;
    let params = |name: &str, email: &str| RegisterParams {
        email: email.to_string(),
        password: "pw".to_string(),
        name: name.to_string(),
    };
    let dup = User::create_with_password(&params("Ada 2", "ada@example.com"), db).await;
    assert!(matches!(dup, Err(ModelError::Validation(_))), "{dup:?}");
    let short = User::create_with_password(&params("A", "a@example.com"), db).await;
    assert!(matches!(short, Err(ModelError::Validation(_))), "{short:?}");
    assert!(matches!(
        User::find_by_pid("not-a-uuid", db).await,
        Err(ModelError::EntityNotFound)
    ));
}

#[tokio::test]
#[serial]
async fn stats_count_posts_per_status() {
    let boot = boot_test::<App>().await.unwrap();
    let db = &boot.app_context.db;
    let ada = user(db, "Ada").await;
    let empty = ada.clone().stats(db).await.unwrap();
    assert_eq!(
        (empty.drafts, empty.published, empty.comments_received),
        (0, 0, 0)
    );
    draft(db, &ada, "d", &[]).await;
    published(db, &ada, "p1", &[]).await;
    published(db, &ada, "p2", &[]).await;
    let stats = ada.stats(db).await.unwrap();
    assert_eq!((stats.drafts, stats.published), (1, 2));
}
