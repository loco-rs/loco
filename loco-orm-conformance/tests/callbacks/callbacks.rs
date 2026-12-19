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
        .set(HaltedDeveloper::first_name, "cancel")
        .create()
        .on(&tx)
        .await;
    check("L398", &saved.is_ok());
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_save_throwing_abort() {
    HALTED_AFTER_CALLED.store(false, Ordering::SeqCst);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let david = CanceledDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let saved = david.clone().change().update().on(&tx).await;
    check("L405", &saved.is_ok());
    let saved = david.clone().change().update().on(&tx).await;
    check_err("L406", &saved);
    check("L407", &david);

    let someone = HaltedDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let saved = someone
        .change()
        .set(HaltedDeveloper::first_name, "cancel")
        .update()
        .on(&tx)
        .await;
    check("L418", &saved.is_ok());
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_update_throwing_abort() {
    HALTED_AFTER_CALLED.store(false, Ordering::SeqCst);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let someone = HaltedDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let saved = someone
        .change()
        .set(HaltedDeveloper::first_name, "cancel")
        .update()
        .on(&tx)
        .await;
    check("L426", &saved.is_ok());
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_destroy_throwing_abort() {
    HALTED_AFTER_CALLED.store(false, Ordering::SeqCst);
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;

    let david = CanceledDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let destroyed = david.clone().destroy().on(&tx).await;
    check("L432", &destroyed.is_ok());
    let destroyed = david.clone().destroy().on(&tx).await;
    check_err("L433", &destroyed);
    check("L434", &david);
    // `ImmutableDeveloper.find_by_id(1)`: the row is still there.
    let found = CanceledDeveloper::filter(CanceledDeveloper::id.eq(Id::new(1)))
        .first()
        .on(&tx)
        .await;
    check("L435", &found);

    // `cancel_before_destroy = true` on the instance: the row carries the flag.
    let mut someone = HaltedDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    someone.first_name = Some("cancel".to_owned());
    let destroyed = someone.clone().destroy().on(&tx).await;
    check("L439", &destroyed.is_ok());
    let destroyed = someone.destroy().on(&tx).await;
    check_err("L440", &destroyed);
    check(
        "L441",
        &HALTED_AFTER_CALLED.load(Ordering::SeqCst).then_some(true),
    );
}

// ---- the callback chain (unit A3, D127) --------------------------------------------------------
//
// `CallbackDeveloper` registers four callbacks (`:method`, `:proc`, `:object`, `:block`) at every
// point (`ar::assoc::a3`); Rails' per-instance `history` is the process-wide log, taken with
// `take_history()` after the Rails line that builds the instance. `after_commit` needs a commit
// that really happens, so those rows run on `Cx::isolated` and write through `cx.db()`.

use loco_orm_conformance::ar::assoc::a3::{
    take_history, take_log, CallbackDeveloper, ChildDeveloper, ContextualDeveloper,
    HaltedValidationDeveloper, OnCallbacksDeveloper, ParentDeveloper, PARENT_CALLED,
};

#[tokio::test]
async fn callbacks__test_initialize() {
    let cx = Cx::new(FIXTURES).await;
    let _tx = cx.tx().await;
    take_history();
    let _david = CallbackDeveloper::new();
    check("L154", &take_history());
}

#[tokio::test]
async fn callbacks__test_find() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_history();
    let _david = CallbackDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    check("L164", &take_history());
}

#[tokio::test]
async fn callbacks__test_new_valid() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_history();
    let david = CallbackDeveloper::new();
    david.validate_with().on(&tx).await.unwrap();
    check("L179", &take_history());
}

#[tokio::test]
async fn callbacks__test_existing_valid() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_history();
    let david = CallbackDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    david.change().validate_with().on(&tx).await.unwrap();
    check("L198", &take_history());
}

#[tokio::test]
async fn callbacks__test_create() {
    let cx = Cx::isolated(FIXTURES).await;
    take_history();
    CallbackDeveloper::new()
        .set(CallbackDeveloper::name, "David")
        .set(CallbackDeveloper::salary, 1_000_000)
        .create()
        .on(cx.db())
        .await
        .unwrap();
    check("L220", &take_history());
}

#[tokio::test]
async fn callbacks__test_validate_on_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_log();
    OnCallbacksDeveloper::new()
        .set(OnCallbacksDeveloper::name, "David")
        .set(OnCallbacksDeveloper::salary, 1_000_000)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L258", &take_log());
}

#[tokio::test]
async fn callbacks__test_validate_on_contextual_create() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_log();
    ContextualDeveloper::new()
        .set(ContextualDeveloper::name, "David")
        .set(ContextualDeveloper::salary, 1_000_000)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L269", &take_log());
}

#[tokio::test]
async fn callbacks__test_update() {
    let cx = Cx::isolated(FIXTURES).await;
    take_history();
    // `david = CallbackDeveloper.find(1); david.save`: nothing changed, the callbacks still run.
    let david = CallbackDeveloper::find(Id::new(1))
        .on(cx.db())
        .await
        .unwrap();
    david.change().update().on(cx.db()).await.unwrap();
    check("L281", &take_history());
}

#[tokio::test]
async fn callbacks__test_validate_on_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = OnCallbacksDeveloper::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap();
    take_log();
    david.change().update().on(&tx).await.unwrap();
    check("L324", &take_log());
}

#[tokio::test]
async fn callbacks__test_validate_on_contextual_update() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let david = ContextualDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    take_log();
    david.change().update().on(&tx).await.unwrap();
    check("L336", &take_log());
}

#[tokio::test]
async fn callbacks__test_destroy() {
    let cx = Cx::isolated(FIXTURES).await;
    take_history();
    let david = CallbackDeveloper::find(Id::new(1))
        .on(cx.db())
        .await
        .unwrap();
    david.destroy().on(cx.db()).await.unwrap();
    check("L348", &take_history());
}

#[tokio::test]
async fn callbacks__test_delete() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_history();
    let david = CallbackDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    // `CallbackDeveloper.delete(david.id)`: no callbacks.
    CallbackDeveloper::filter(CallbackDeveloper::id.eq(david.id))
        .delete_all()
        .on(&tx)
        .await
        .unwrap();
    check("L375", &take_history());
}

#[tokio::test]
async fn callbacks__test_callback_throwing_abort() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    take_history();
    let david = HaltedValidationDeveloper::find(Id::new(1))
        .on(&tx)
        .await
        .unwrap();
    let _ = david.change().update().on(&tx).await;
    check("L447", &take_history());
}

#[tokio::test]
async fn callbacks__test_inheritance_of_callbacks() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    PARENT_CALLED.store(false, Ordering::SeqCst);
    // `assert_not parent.after_save_called` (nil before the save).
    check(
        "L466",
        &PARENT_CALLED.load(Ordering::SeqCst).then_some(true),
    );
    ParentDeveloper::new().create().on(&tx).await.unwrap();
    check("L468", &PARENT_CALLED.load(Ordering::SeqCst));
    PARENT_CALLED.store(false, Ordering::SeqCst);
    check(
        "L471",
        &PARENT_CALLED.load(Ordering::SeqCst).then_some(true),
    );
    ChildDeveloper::new().create().on(&tx).await.unwrap();
    check("L473", &PARENT_CALLED.load(Ordering::SeqCst));
}

/// `dirty_test.rb:922`: after the `yield` of an `around_create` the row is the stored one, so
/// `changed?` is false and `id_in_database` is set: the after half sees the stored row.
#[tokio::test]
async fn dirty__test_changed_in_around_callbacks_after_yield_returns_false() {
    use loco_orm_conformance::ar::assoc::a3::AroundPerson;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = AroundPerson::new()
        .set(AroundPerson::first_name, "Sean")
        .create()
        .on(&tx)
        .await;
    check("L938", &person.is_ok());
}
