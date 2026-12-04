//! `callbacks_test.rb`.
//!
//! The abort rows. `throw(:abort)` in a `before_*` callback is a `before_*` hook that returns
//! `Error::aborted::<Self>(op)` (`ar::CanceledDeveloper`, `ar::HaltedDeveloper`); `save` and
//! `destroy` returning `false` is the `Err`, `save!` and `destroy!` raising
//! `RecordNotSaved`/`RecordNotDestroyed` is the same `Err` (both map to `Error::Aborted`).
//!
//! Rails flags `CallbackHaltedDeveloper` per instance (`cancel_before_create = true`); a hook
//! is a function of the row, so the flag is `first_name = "cancel"` (see `ar::HaltedDeveloper`),
//! and `after_*_called` is `ar::HALTED_AFTER_CALLED`. Left out: `valid?` on a record (a
//! hooked model's validations are not hooks), `RecordInvalid` for a salary outside
//! `50000..200000` (no validation on these models), and `exc.record` (the error carries the
//! model name, not the record; the record the Rails line compares it with is checked instead).

use std::sync::atomic::Ordering;

use loco_orm_conformance::ar::{CanceledDeveloper, HaltedDeveloper, HALTED_AFTER_CALLED};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["developers"];

/// `assert_save_callbacks_not_called` (`callbacks_test.rb:387`): Rails reads three ivars that
/// are `nil` when no callback ran.
fn assert_save_callbacks_not_called() {
    let called = HALTED_AFTER_CALLED.load(Ordering::SeqCst).then_some(true);
    for line in ["L388", "L389", "L390"] {
        check(line, &called);
    }
}

#[tokio::test]
async fn callbacks__test_before_create_throwing_abort() {
    HALTED_AFTER_CALLED.store(false, Ordering::SeqCst);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let saved = HaltedDeveloper::new()
        .first_name("cancel")
        .create(&tx)
        .await;
    check("L398", &saved.is_ok());
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_save_throwing_abort() {
    HALTED_AFTER_CALLED.store(false, Ordering::SeqCst);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let david = CanceledDeveloper::find(Id::new(1), &tx).await.unwrap();
    let saved = david.clone().change().update(&tx).await;
    check("L405", &saved.is_ok());
    let saved = david.clone().change().update(&tx).await;
    check_err("L406", &saved);
    check("L407", &david);

    let someone = HaltedDeveloper::find(Id::new(1), &tx).await.unwrap();
    let saved = someone.change().first_name("cancel").update(&tx).await;
    check("L418", &saved.is_ok());
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_update_throwing_abort() {
    HALTED_AFTER_CALLED.store(false, Ordering::SeqCst);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let someone = HaltedDeveloper::find(Id::new(1), &tx).await.unwrap();
    let saved = someone.change().first_name("cancel").update(&tx).await;
    check("L426", &saved.is_ok());
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_destroy_throwing_abort() {
    HALTED_AFTER_CALLED.store(false, Ordering::SeqCst);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let david = CanceledDeveloper::find(Id::new(1), &tx).await.unwrap();
    let destroyed = david.clone().delete(&tx).await;
    check("L432", &destroyed.is_ok());
    let destroyed = david.clone().delete(&tx).await;
    check_err("L433", &destroyed);
    check("L434", &david);
    // `ImmutableDeveloper.find_by_id(1)`: the row is still there.
    let found = CanceledDeveloper::filter(CanceledDeveloper::id.eq(Id::new(1)))
        .first(&tx)
        .await;
    check("L435", &found);

    // `cancel_before_destroy = true` on the instance: the row carries the flag.
    let mut someone = HaltedDeveloper::find(Id::new(1), &tx).await.unwrap();
    someone.first_name = Some("cancel".to_owned());
    let destroyed = someone.clone().delete(&tx).await;
    check("L439", &destroyed.is_ok());
    let destroyed = someone.delete(&tx).await;
    check_err("L440", &destroyed);
    check(
        "L441",
        &HALTED_AFTER_CALLED.load(Ordering::SeqCst).then_some(true),
    );
}
