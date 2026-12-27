use reference_spa::{app::App, models::user::User};

use loco_rs::testing::prelude::*;

/// Destroys a user of its own, not a fixture: every test signs in the same
/// fixtures, and on PostgreSQL deleting one would wait for all of them.
#[tokio::test]
async fn deletes_the_user_with_an_email() -> Result<()> {
    let app = boot_test::<App>().await?;
    let email = "gone@example.com";
    app.run_task(
        "user:create",
        &[("email", email), ("password", "securepassword")],
    )
    .await?;

    app.run_task("user:delete", &[("email", email), ("force", "true")])
        .await?;

    let user = app.scope(User::find_by_email(email)).await?;
    assert!(user.is_none());
    Ok(())
}

/// Without a yes the task fails and says so; it never reports a delete it
/// did not do.
#[tokio::test]
async fn deletes_nobody_without_a_yes() -> Result<()> {
    let app = boot_test::<App>().await?;
    let email = "kept@example.com";
    app.run_task(
        "user:create",
        &[("email", email), ("password", "securepassword")],
    )
    .await?;

    assert!(app
        .run_task("user:delete", &[("email", email)])
        .await
        .is_err());

    let user = app.scope(User::find_by_email(email)).await?;
    assert!(user.is_some());
    Ok(())
}
