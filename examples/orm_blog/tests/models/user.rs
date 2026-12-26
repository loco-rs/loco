use loco_rs::model::ModelError;
use orm_blog::models::user::{RegisterParams, User};

use crate::support::{draft, published, user};

#[tokio::test]
async fn create_hashes_the_password_and_generates_keys() {
    crate::support::with_app(async |_ctx| {
        let ada = user("Ada").await;
        assert_ne!(ada.password, "password");
        assert!(ada.verify_password("password"));
        assert!(!ada.verify_password("wrong"));
        assert!(ada.api_key.starts_with("lo-"));
        assert_eq!(
            User::find_by_pid(&ada.pid.to_string()).await.unwrap().id,
            ada.id
        );
        assert!(User::find_by_email("ada@example.com")
            .await
            .unwrap()
            .is_some());
        assert!(User::find_by_email("who@example.com")
            .await
            .unwrap()
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn email_is_unique_and_name_has_a_length() {
    crate::support::with_app(async |_ctx| {
        user("Ada").await;
        let params = |name: &str, email: &str| RegisterParams {
            email: email.to_string(),
            password: "pw".to_string(),
            name: name.to_string(),
        };
        let dup = User::create_with_password(&params("Ada 2", "ada@example.com")).await;
        assert!(matches!(dup, Err(ModelError::Validation(_))), "{dup:?}");
        let short = User::create_with_password(&params("A", "a@example.com")).await;
        assert!(matches!(short, Err(ModelError::Validation(_))), "{short:?}");
        assert!(matches!(
            User::find_by_pid("not-a-uuid").await,
            Err(ModelError::EntityNotFound)
        ));
    })
    .await;
}

#[tokio::test]
async fn stats_count_posts_per_status() {
    crate::support::with_app(async |_ctx| {
        let ada = user("Ada").await;
        let empty = ada.clone().stats().await.unwrap();
        assert_eq!(
            (empty.drafts, empty.published, empty.comments_received),
            (0, 0, 0)
        );
        draft(&ada, "d", &[]).await;
        published(&ada, "p1", &[]).await;
        published(&ada, "p2", &[]).await;
        let stats = ada.stats().await.unwrap();
        assert_eq!((stats.drafts, stats.published), (1, 2));
    })
    .await;
}
