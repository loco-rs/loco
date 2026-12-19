//! Unit RR (D219): `suppressor_test.rb`. `Model.suppress { .. }` is `db.suppress::<Model>()`: an
//! executor on which a `create` or `update` of that model writes nothing and answers
//! `Error::Suppressed` (Rails answers the unsaved record). The guard is a value; code that does
//! not go through it is not suppressed.
use loco_orm_conformance::ar::rr::{RrNotification, RrUser, RrUserWithNotification};
use loco_orm_conformance::prelude::*;

const NO_FIXTURES: &[&str] = &[];

async fn notifications(db: &impl Executor) -> i64 {
    RrNotification::query().count().on(db).await.unwrap()
}

#[tokio::test]
async fn suppressor__test_suppresses_create() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    let before = notifications(&tx).await;
    let quiet = tx.suppress::<RrNotification>();
    // `Notification.create; create!; new.save; new.save!`
    RrNotification::new()
        .create()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    RrNotification::new()
        .set(RrNotification::message, "x")
        .create()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    RrNotification::new()
        .create()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    RrNotification::new()
        .set(RrNotification::message, "y")
        .create()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    check("L9", &(notifications(&tx).await - before));
}

#[tokio::test]
async fn suppressor__test_suppresses_update() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    let user = RrUser::new()
        .set(RrUser::token, "asdf")
        .create()
        .on(&tx)
        .await
        .unwrap();
    let quiet = tx.suppress::<RrUser>();
    // `user.update token: ..; update!; token = ..; save; save!`
    user.clone()
        .change()
        .set(RrUser::token, "ghjkl")
        .update()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    check("L24", &user.reload().on(&tx).await.unwrap().token);
    user.clone()
        .change()
        .set(RrUser::token, "zxcvbnm")
        .update()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    check("L27", &user.reload().on(&tx).await.unwrap().token);
    user.clone()
        .change()
        .set(RrUser::token, "qwerty")
        .update()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    check("L31", &user.reload().on(&tx).await.unwrap().token);
    user.clone()
        .change()
        .set(RrUser::token, "uiop")
        .update()
        .on(&quiet)
        .await
        .expect_err("suppressed");
    check("L35", &user.reload().on(&tx).await.unwrap().token);
}

#[tokio::test]
async fn suppressor__test_suppresses_create_in_callback() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    let notifications_before = notifications(&tx).await;
    let users_before = RrUserWithNotification::query()
        .count()
        .on(&tx)
        .await
        .unwrap();
    // `Notification.suppress { UserWithNotification.create! }`: the user is saved, the
    // notification its callback creates is not.
    let quiet = tx.suppress::<RrNotification>();
    RrUserWithNotification::new()
        .create()
        .on(&quiet)
        .await
        .unwrap();
    check(
        "L40/1:assert_equal",
        &(notifications(&tx).await - notifications_before),
    );
    check(
        "L40/4:assert_equal",
        &(RrUserWithNotification::query()
            .count()
            .on(&tx)
            .await
            .unwrap()
            - users_before),
    );
}

#[tokio::test]
async fn suppressor__test_resumes_saving_after_suppression_complete() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    {
        // `Notification.suppress { UserWithNotification.create! }`: the suppressed write is dropped
        // with the guard.
        let quiet = tx.suppress::<RrNotification>();
        RrNotification::new()
            .set(RrNotification::message, "hidden")
            .create()
            .on(&quiet)
            .await
            .expect_err("suppressed");
    }
    let before = notifications(&tx).await;
    RrNotification::new()
        .set(RrNotification::message, "New Comment")
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L50", &(notifications(&tx).await - before));
}

#[tokio::test]
async fn suppressor__test_suppresses_validations_on_create() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    let before = notifications(&tx).await;
    let quiet = tx.suppress::<RrNotification>();
    // `User.create; create!; new.save; new.save!` inside `Notification.suppress`: users are not suppressed.
    RrUser::new().create().on(&quiet).await.unwrap();
    RrUser::new().create().on(&quiet).await.unwrap();
    check("L56", &(notifications(&tx).await - before));
}

#[tokio::test]
async fn suppressor__test_suppresses_when_nested_multiple_times() {
    let cx = Cx::new(NO_FIXTURES).await;
    let tx = cx.tx().await;
    let before = notifications(&tx).await;
    let outer = tx.suppress::<RrNotification>();
    let inner = outer.suppress::<RrNotification>();
    RrNotification::new()
        .create()
        .on(&inner)
        .await
        .expect_err("suppressed");
    RrNotification::new()
        .create()
        .on(&outer)
        .await
        .expect_err("suppressed");
    RrNotification::new()
        .set(RrNotification::message, "z")
        .create()
        .on(&inner)
        .await
        .expect_err("suppressed");
    check("L67", &(notifications(&tx).await - before));
}
