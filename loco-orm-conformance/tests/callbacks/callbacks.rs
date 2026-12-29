//! `callbacks_test.rb`.
//!
//! The abort rows. `throw(:abort)` in a `before_*` callback is a `before_*` callback that returns
//! `Error::aborted::<Self>(op)`; `save` and `destroy` returning `false` is the `Err`, `save!` and
//! `destroy!` raising `RecordNotSaved`/`RecordNotDestroyed` is the same `Err` (`Error::Aborted`,
//! `Error::NotDestroyed`).
//!
//! Rails flags `CallbackHaltedDeveloper` per instance (`cancel_before_create = true`); a callback
//! is a function of the row, so the flag is the value of `first_name` (`"cancel_before_create"`),
//! and the `after_*_called` readers are the names in [`CALLED`].

use std::sync::Mutex;

use loco_orm::Op;
use loco_orm_conformance::oracle::{check_passes, inheritance_gap, unchecked};
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["developers"];

/// `after_save_called`, `after_create_called`, .. of the `CallbackHaltedDeveloper` under test.
static CALLED: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

fn after(event: &'static str) {
    CALLED.lock().unwrap().push(event);
}

/// `someone.after_save_called`: `true`, or nil when the callback did not run.
fn called(event: &str) -> Option<bool> {
    CALLED.lock().unwrap().contains(&event).then_some(true)
}

/// `CallbackHaltedDeveloper` (`callbacks_test.rb:132`).
#[model(table_name = "developers", callbacks)]
struct HaltedDeveloper {
    id: Id<HaltedDeveloper>,
    name: Option<String>,
    first_name: Option<String>,
    #[column(default)]
    salary: Option<i32>,
}

/// `throw(:abort) if @<flag>`.
fn abort_if(flag: &str, held: Option<&str>, op: Op) -> Result<()> {
    if held == Some(flag) {
        return Err(Error::aborted::<HaltedDeveloper>(op));
    }
    Ok(())
}

impl Callbacks for HaltedDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|d| {
            abort_if(
                "cancel_before_save",
                d.get(Self::first_name).as_deref(),
                Op::Update,
            )
        });
        chain.before_create(|d| {
            abort_if(
                "cancel_before_create",
                d.get(Self::first_name).as_deref(),
                Op::Create,
            )
        });
        chain.before_update(|d| {
            abort_if(
                "cancel_before_update",
                d.get(Self::first_name).as_deref(),
                Op::Update,
            )
        });
        chain.before_destroy(|d| {
            abort_if("cancel_before_destroy", d.first_name.as_deref(), Op::Delete)
        });
        chain.after_save(|_| {
            after("save");
            Ok(())
        });
        chain.after_update(|_| {
            after("update");
            Ok(())
        });
        chain.after_create(|_| {
            after("create");
            Ok(())
        });
        chain.after_destroy(|_| {
            after("destroy");
            Ok(())
        });
    }
}

/// `DeveloperWithCanceledCallbacks` (`callbacks_test.rb:72`): `before_save` and `before_destroy` always
/// `throw(:abort)`, and the salary is between 50000 and 200000.
#[model(table_name = "developers", callbacks)]
struct CanceledDeveloper {
    id: Id<CanceledDeveloper>,
    name: Option<String>,
    first_name: Option<String>,
    #[column(default)]
    #[validate(inclusion = 50_000..=200_000)]
    salary: Option<i32>,
    firm_id: Option<i64>,
    mentor_id: Option<i32>,
    legacy_created_at: Option<NaiveDateTime>,
    legacy_updated_at: Option<NaiveDateTime>,
    legacy_created_on: Option<NaiveDateTime>,
    legacy_updated_on: Option<NaiveDateTime>,
}
loco_orm_conformance::ser_model!(CanceledDeveloper);

impl Callbacks for CanceledDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|_| Err(Error::aborted::<Self>(Op::Update)));
        chain.before_destroy(|_| Err(Error::aborted::<Self>(Op::Delete)));
    }
}

/// What `save` / `destroy` answers: `false` when a callback halted the write or a rule refused the record. Any
/// other error is raised, as in Rails.
fn written<T>(result: &Result<T>) -> bool {
    match result {
        Ok(_) => true,
        Err(Error::Aborted { .. } | Error::NotDestroyed { .. } | Error::Validation(_)) => false,
        Err(e) => panic!("the write raised {e}"),
    }
}

/// `assert_save_callbacks_not_called` (`callbacks_test.rb:387`).
fn assert_save_callbacks_not_called() {
    check("L388", &called("save"));
    check("L389", &called("create"));
    check("L390", &called("update"));
}

/// Why `assert_equal david, exc.record` is not asked.
const NO_RECORD: &str =
    "`Error::Aborted` names the model and the write; the caller still holds the record it sent";

#[tokio::test]
async fn callbacks__test_before_create_throwing_abort() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    CALLED.lock().unwrap().clear();
    let someone = HaltedDeveloper::new().set(HaltedDeveloper::first_name, "cancel_before_create");
    check("L397", &someone.validate().is_ok());
    check("L398", &written(&someone.create().on(&tx).await));
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_save_throwing_abort() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    CALLED.lock().unwrap().clear();

    let david = CanceledDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    check("L404", &david.change().validate().is_ok());
    check("L405", &written(&david.change().update().on(&tx).await));
    check_err("L406", &david.change().update().on(&tx).await);
    unchecked("L407", &["assert_equal"], NO_RECORD);

    let david = CanceledDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let paid = || david.change().set(CanceledDeveloper::salary, 10_000_000);
    check("L411", &paid().validate().is_err());
    check("L412", &written(&paid().update().on(&tx).await));
    check_err("L413", &paid().update().on(&tx).await);

    let someone = HaltedDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let someone = someone
        .change()
        .set(HaltedDeveloper::first_name, "cancel_before_save");
    check("L417", &someone.validate().is_ok());
    check("L418", &written(&someone.update().on(&tx).await));
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_update_throwing_abort() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    CALLED.lock().unwrap().clear();
    let someone = HaltedDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    let someone = someone
        .change()
        .set(HaltedDeveloper::first_name, "cancel_before_update");
    check("L425", &someone.validate().is_ok());
    check("L426", &written(&someone.update().on(&tx).await));
    assert_save_callbacks_not_called();
}

#[tokio::test]
async fn callbacks__test_before_destroy_throwing_abort() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    CALLED.lock().unwrap().clear();

    let david = CanceledDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    check("L432", &written(&david.clone().destroy().on(&tx).await));
    let raised = david.clone().destroy().on(&tx).await;
    check_err("L433", &raised);
    // `assert_equal david, exc.record`: the same model and id. The error names both.
    let named = match &raised {
        Err(Error::NotDestroyed { model, key }) => Some((*model, key.as_str())),
        _ => None,
    };
    check_passes(
        "L434",
        named == Some(("CanceledDeveloper", format!("id={}", david.id).as_str())),
    );
    // `ImmutableDeveloper.find_by_id(1)`: the row is still there.
    let found = CanceledDeveloper::find_by(CanceledDeveloper::id.eq(Id::new(1)))
        .on(&tx)
        .await;
    check("L435", &found);

    // `cancel_before_destroy = true` on the instance: the row carries the flag.
    let mut someone = HaltedDeveloper::find(Id::new(1)).on(&tx).await.unwrap();
    someone.first_name = Some("cancel_before_destroy".to_owned());
    check("L439", &written(&someone.clone().destroy().on(&tx).await));
    check_err("L440", &someone.destroy().on(&tx).await);
    check("L441", &called("destroy"));
}

// ---- the callback chain (unit A3, D127) --------------------------------------------------------
//
// `CallbackDeveloper` registers four callbacks (`:method`, `:proc`, `:object`, `:block`) at every
// point (`ar::assoc::a3`); Rails' per-instance `history` is the process-wide log, taken with
// `take_history()` after the Rails line that builds the instance. `after_commit` needs a commit
// that really happens, so those rows run on `Cx::isolated` and write through `cx.db()`.

use std::sync::atomic::Ordering;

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
    // A model does not inherit (D6283): the two name the same callback. That a child gets it from its
    // parent is the known gap.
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
    let _ = inheritance_gap();
}

/// `dirty_test.rb:922`: `people` with `around_create :check_around`, which raises after the `yield` when the record is
/// still changed, or has no saved changes or no `id_in_database`. The after half of `around_create` sees the stored row;
/// what the write changed (`saved_changes?`) is told to an `after_save` callback.
#[model(table_name = "people", callbacks)]
struct AroundPerson {
    id: Id<AroundPerson>,
    first_name: String,
    #[lock_version]
    lock_version: i32,
    #[timestamp(created)]
    created_at: NaiveDateTime,
    #[timestamp(updated)]
    updated_at: NaiveDateTime,
}

impl Callbacks for AroundPerson {
    fn callbacks(chain: &mut Chain<Self>) {
        let raised = |why: &str| Err(Error::Configuration(why.to_owned()));
        chain.around_create(move |_| {
            Ok(Box::new(move |stored: Option<&Self>| {
                let Some(stored) = stored else {
                    return raised("id_in_database should not be nil");
                };
                if stored.change().has_changes_to_save() {
                    return raised("changed? should be false");
                }
                if stored.id.into_inner() == 0 {
                    return raised("id_in_database should not be nil");
                }
                Ok(())
            }))
        });
        chain.after_save_changes(move |_, saved| {
            if saved.any() {
                Ok(())
            } else {
                raised("saved_changes? should be true")
            }
        });
    }
}

#[tokio::test]
async fn dirty__test_changed_in_around_callbacks_after_yield_returns_false() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let person = AroundPerson::new()
        .set(AroundPerson::first_name, "Sean")
        .create()
        .on(&tx)
        .await
        .unwrap_or_else(|e| panic!("create!: {e}"));
    check("L938", &!person.change().has_changes_to_save());
}
