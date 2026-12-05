//! Unit A3: callback-chain fixture models (D127).
//!
//! Rails keeps a callback's `history` per instance; a chain callback is a function of the row,
//! so the history is one process-wide log, cleared with [`take_history`] / [`take_log`].
#![allow(missing_docs)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use loco_orm::prelude::*;

use crate::mig::Sym;

static HISTORY: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn push(event: &str, kind: &str) {
    HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((event.to_owned(), kind.to_owned()));
}

/// Rails' `david.history` of `CallbackDeveloper`: `[[:after_find, :method], ..]`.
pub fn take_history() -> Vec<(Sym, Sym)> {
    std::mem::take(&mut *HISTORY.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
        .into_iter()
        .map(|(e, k)| (Sym::new(&e), Sym::new(&k)))
        .collect()
}

/// A plain symbol history (`OnCallbacksDeveloper#history`).
pub fn log(event: &str) {
    LOG.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(event.to_owned());
}

pub fn take_log() -> Vec<Sym> {
    std::mem::take(&mut *LOG.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
        .iter()
        .map(|e| Sym::new(e))
        .collect()
}

/// Register one callback per Rails kind (`:method`, `:proc`, `:object`, `:block`), in that order.
macro_rules! four {
    ($chain:expr, $reg:ident, $event:literal, |$($arg:pat_param),*| $ret:expr) => {{
        $chain.$reg(|$($arg),*| { push($event, "method"); $ret });
        $chain.$reg(|$($arg),*| { push($event, "proc"); $ret });
        $chain.$reg(|$($arg),*| { push($event, "object"); $ret });
        $chain.$reg(|$($arg),*| { push($event, "block"); $ret });
    }};
}

/// Every `ActiveRecord::Callbacks::CALLBACKS` entry but `around_*` and `after_touch`, four times.
fn register_all<M: Model>(chain: &mut Chain<M>) {
    four!(chain, after_initialize, "after_initialize", |_| ());
    four!(chain, after_find, "after_find", |_| ());
    four!(chain, before_validation, "before_validation", |_| Ok(()));
    four!(chain, after_validation, "after_validation", |_| Ok(()));
    four!(chain, before_save, "before_save", |_| Ok(()));
    four!(chain, before_create, "before_create", |_| Ok(()));
    four!(chain, after_create, "after_create", |_| Ok(()));
    four!(chain, before_update, "before_update", |_| Ok(()));
    four!(chain, after_update, "after_update", |_| Ok(()));
    four!(chain, after_save, "after_save", |_| Ok(()));
    four!(chain, before_destroy, "before_destroy", |_| Ok(()));
    four!(chain, after_destroy, "after_destroy", |_| Ok(()));
    four!(chain, after_commit, "after_commit", |_, _| ());
    four!(chain, after_rollback, "after_rollback", |_, _| ());
}

/// `CallbackDeveloper` (`callbacks_test.rb:7`).
#[model(table = "developers", hooks)]
pub struct CallbackDeveloper {
    pub id: Id<CallbackDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(CallbackDeveloper);

impl Hooks for CallbackDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        register_all(chain);
    }
}

/// `CallbackDeveloperWithHaltedValidation`: the same, then a `before_validation` that aborts.
#[model(table = "developers", hooks)]
pub struct HaltedValidationDeveloper {
    pub id: Id<HaltedValidationDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(HaltedValidationDeveloper);

impl Hooks for HaltedValidationDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        register_all(chain);
        chain.before_validation(|_| {
            push("before_validation", "throwing_abort");
            Err(Error::aborted::<Self>(Op::Update))
        });
        chain.before_validation(|_| {
            push("before_validation", "should_never_get_here");
            Ok(())
        });
    }
}

/// `OnCallbacksDeveloper`: validation callbacks with `on: :create` / `on: :update`.
#[model(table = "developers", hooks)]
pub struct OnCallbacksDeveloper {
    pub id: Id<OnCallbacksDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(OnCallbacksDeveloper);

impl Hooks for OnCallbacksDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                log("before_validation");
                Ok(())
            })
            .before_validation_on(Op::Create, |_| {
                log("before_validation_on_create");
                Ok(())
            })
            .before_validation_on(Op::Update, |_| {
                log("before_validation_on_update");
                Ok(())
            })
            .validate(|_, _| log("validate"))
            .after_validation(|_| {
                log("after_validation");
                Ok(())
            })
            .after_validation_on(Op::Create, |_| {
                log("after_validation_on_create");
                Ok(())
            })
            .after_validation_on(Op::Update, |_| {
                log("after_validation_on_update");
                Ok(())
            });
    }
}

/// `ContextualCallbacksDeveloper`: `on: [:create, :update]` naming the context it ran in.
#[model(table = "developers", hooks)]
pub struct ContextualDeveloper {
    pub id: Id<ContextualDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(ContextualDeveloper);

impl Hooks for ContextualDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_validation(|_| {
            log("before_validation");
            Ok(())
        });
        for (op, name) in [(Op::Create, "create"), (Op::Update, "update")] {
            chain.before_validation_on(op, move |_| {
                log(&format!("before_validation_on_{name}"));
                Ok(())
            });
        }
        chain.validate(|_, _| log("validate"));
        chain.after_validation(|_| {
            log("after_validation");
            Ok(())
        });
        for (op, name) in [(Op::Create, "create"), (Op::Update, "update")] {
            chain.after_validation_on(op, move |_| {
                log(&format!("after_validation_on_{name}"));
                Ok(())
            });
        }
    }
}

/// Whether a `ParentDeveloper` / `ChildDeveloper` `before_validation` ran (`after_save_called`).
pub static PARENT_CALLED: AtomicBool = AtomicBool::new(false);

fn parent_callbacks<M: Model>(chain: &mut Chain<M>) {
    chain.before_validation(|_| {
        PARENT_CALLED.store(true, Ordering::SeqCst);
        Ok(())
    });
}

/// `ParentDeveloper`: `before_validation { |record| record.after_save_called = true }`.
#[model(table = "developers", hooks)]
pub struct ParentDeveloper {
    pub id: Id<ParentDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(ParentDeveloper);

impl Hooks for ParentDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        parent_callbacks(chain);
    }
}

/// `ChildDeveloper < ParentDeveloper`: the same callbacks, inherited.
#[model(table = "developers", hooks)]
pub struct ChildDeveloper {
    pub id: Id<ChildDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(ChildDeveloper);

impl Hooks for ChildDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        parent_callbacks(chain);
    }
}

static ORDER: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());

fn order(event: impl Into<serde_json::Value>) {
    ORDER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(event.into());
}

/// `CallbackOrderTest` history: numbers and strings, as the Ruby array holds them.
pub fn take_order() -> Vec<serde_json::Value> {
    std::mem::take(&mut *ORDER.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

/// `CallbackOrderTest::Behavior`.
fn order_callbacks<M: Model>(chain: &mut Chain<M>, in_order: bool) {
    if in_order {
        chain.commit_in_definition_order();
    }
    chain.after_commit(|_, _| order(3));
    chain.after_commit(|_, _| order(4));
    chain.after_commit_prepend(|_, _| order("prepend 1"));
    chain.after_commit_prepend(|_, _| order("prepend 2"));
    chain.after_commit_on(&[Op::Create, Op::Update], |_, _| order("save"));
    chain.after_commit_on(&[Op::Create], |_, _| order("create"));
    chain.after_commit_on(&[Op::Update], |_, _| order("update"));
    chain.after_commit_on(&[Op::Delete], |_, _| order("destroy"));
    chain.after_rollback(|_, _| order("rollback1"));
    chain.after_rollback(|_, _| order("rollback2"));
    chain.before_commit(|_, _| order(1));
    chain.before_commit(|_, _| order(2));
}

macro_rules! ordered_topic {
    ($name:ident, $in_order:literal) => {
        #[model(table = "topics", hooks)]
        pub struct $name {
            pub id: Id<$name>,
            #[column(max_len = 250)]
            pub title: Option<String>,
            #[column(default)]
            pub approved: Option<bool>,
        }
        crate::ser_model!($name);

        impl Hooks for $name {
            fn callbacks(chain: &mut Chain<Self>) {
                order_callbacks(chain, $in_order);
            }
        }
    };
}

ordered_topic!(OrderedTopic, true);
ordered_topic!(ReversedTopic, false);

/// Whether a `TouchedOwner` heard its commit (`owner.on_after_commit { flag = true }`).
pub static OWNER_COMMITTED: AtomicBool = AtomicBool::new(false);

/// `Owner` with an `after_commit` callback.
#[model(table = "owners", hooks)]
pub struct TouchedOwner {
    #[key]
    pub owner_id: Id<TouchedOwner>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TouchedOwner);

impl Hooks for TouchedOwner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_commit(|_, _| OWNER_COMMITTED.store(true, Ordering::SeqCst));
    }
}

/// `Pet`: `belongs_to :owner, touch: true`.
#[model(table = "pets")]
#[belongs_to(owner: TouchedOwner, foreign_key = owner_id, touch)]
pub struct TouchingPet {
    #[key]
    pub pet_id: Id<TouchingPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<TouchedOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(TouchingPet);

/// `topics` with `updated_at` managed, so `touch` writes, and the commit callbacks of
/// `add_transaction_execution_blocks` registered by action.
#[model(table = "topics", hooks)]
pub struct TouchedTopic {
    pub id: Id<TouchedTopic>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TouchedTopic);

impl Hooks for TouchedTopic {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_commit_on(&[Op::Create], |_, _| log("commit_on_create"));
        chain.after_commit_on(&[Op::Update], |_, _| log("commit_on_update"));
        chain.after_commit_on(&[Op::Delete], |_, _| log("commit_on_destroy"));
        chain.after_rollback_on(&[Op::Update], |_, _| log("rollback_on_update"));
    }
}
