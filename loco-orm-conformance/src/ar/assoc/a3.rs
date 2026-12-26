//! Unit A3: callback-chain fixture models (D127).
//!
//! Rails keeps a callback's `history` per instance; a chain callback is a function of the row,
//! so the history is one process-wide log, cleared with [`take_history`] / [`take_log`].
#![allow(missing_docs)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::Model;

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
    std::mem::take(
        &mut *HISTORY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
    .into_iter()
    .map(|(e, k)| (Sym::new(&e), Sym::new(&k)))
    .collect()
}

/// A plain symbol history (`OnCallbacksDeveloper#history`).
pub fn log(event: &str) {
    LOG.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(event.to_owned());
}

pub fn take_log() -> Vec<Sym> {
    std::mem::take(
        &mut *LOG
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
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
#[model(table_name = "developers", callbacks)]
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

impl Callbacks for CallbackDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        register_all(chain);
    }
}

/// `CallbackDeveloperWithHaltedValidation`: the same, then a `before_validation` that aborts.
#[model(table_name = "developers", callbacks)]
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

impl Callbacks for HaltedValidationDeveloper {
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
#[model(table_name = "developers", callbacks)]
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

impl Callbacks for OnCallbacksDeveloper {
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
#[model(table_name = "developers", callbacks)]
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

impl Callbacks for ContextualDeveloper {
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
#[model(table_name = "developers", callbacks)]
pub struct ParentDeveloper {
    pub id: Id<ParentDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(ParentDeveloper);

impl Callbacks for ParentDeveloper {
    fn callbacks(chain: &mut Chain<Self>) {
        parent_callbacks(chain);
    }
}

/// `ChildDeveloper < ParentDeveloper`: the same callbacks, inherited.
#[model(table_name = "developers", callbacks)]
pub struct ChildDeveloper {
    pub id: Id<ChildDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(ChildDeveloper);

impl Callbacks for ChildDeveloper {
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
    std::mem::take(
        &mut *ORDER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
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
        #[model(table_name = "topics", callbacks)]
        pub struct $name {
            pub id: Id<$name>,
            #[column(max_len = 250)]
            pub title: Option<String>,
            #[column(default)]
            pub approved: Option<bool>,
        }
        crate::ser_model!($name);

        impl Callbacks for $name {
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
#[model(table_name = "owners", callbacks)]
pub struct TouchedOwner {
    #[primary_key]
    pub owner_id: Id<TouchedOwner>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TouchedOwner);

impl Callbacks for TouchedOwner {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_commit(|_, _| OWNER_COMMITTED.store(true, Ordering::SeqCst));
    }
}

/// `Pet`: `belongs_to :owner, touch: true`.
#[model(table_name = "pets")]
#[belongs_to(owner: TouchedOwner, foreign_key = owner_id, touch)]
pub struct TouchingPet {
    #[primary_key]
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
#[model(table_name = "topics", callbacks)]
pub struct TouchedTopic {
    pub id: Id<TouchedTopic>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TouchedTopic);

impl Callbacks for TouchedTopic {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_commit_on(&[Op::Create], |_, _| log("commit_on_create"));
        chain.after_commit_on(&[Op::Update], |_, _| log("commit_on_update"));
        chain.after_commit_on(&[Op::Delete], |_, _| log("commit_on_destroy"));
        chain.after_rollback_on(&[Op::Update], |_, _| log("rollback_on_update"));
    }
}

// ---- autosave with callbacks (autosave_association_test.rb) ----------------------------------

/// Rails' `cancel_save_from_callback = true` is instance state; a chain callback is a function
/// of the write, so the flag is the value `"cancel"` in the record's `name` / `catchphrase`.
pub const CANCEL: &str = "cancel";

/// `Pirate`: `has_one :ship` and `has_many :birds` (autosave), `before_save` cancelled by a flag.
#[model(table_name = "pirates", callbacks)]
#[has_one(ship: CancelShip, foreign_key = pirate_id, autosave)]
#[has_many(birds: CancelBird, foreign_key = pirate_id, autosave)]
pub struct CancelPirate {
    pub id: Id<CancelPirate>,
    #[validate(presence)]
    pub catchphrase: Option<String>,
}
crate::ser_model!(CancelPirate);

impl Callbacks for CancelPirate {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|draft| {
            if draft.get(Self::catchphrase).as_deref() == Some(CANCEL) {
                return Err(Error::aborted::<Self>(Op::Create));
            }
            Ok(())
        });
    }
}

/// `Ship`: `belongs_to :pirate` (autosave).
#[model(table_name = "ships", callbacks)]
#[belongs_to(pirate: CancelPirate, foreign_key = pirate_id, autosave)]
pub struct CancelShip {
    pub id: Id<CancelShip>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<CancelPirate>>,
}
crate::ser_model!(CancelShip);

impl Callbacks for CancelShip {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|draft| {
            if draft.get(Self::name).as_deref() == Some(CANCEL) {
                return Err(Error::aborted::<Self>(Op::Create));
            }
            Ok(())
        });
    }
}

/// `Bird`: `belongs_to :pirate`.
#[model(table_name = "birds", callbacks)]
pub struct CancelBird {
    pub id: Id<CancelBird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<CancelPirate>>,
}
crate::ser_model!(CancelBird);

impl Callbacks for CancelBird {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_save(|draft| {
            if draft.get(Self::name).as_deref() == Some(CANCEL) {
                return Err(Error::aborted::<Self>(Op::Create));
            }
            Ok(())
        });
    }
}

use std::sync::atomic::AtomicU32;

/// `Iris`'s `*_callbacks_counter` readers, in the order of `callbacks_test` lines 318..323.
pub static IRIS: [AtomicU32; 6] = [
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
    AtomicU32::new(0),
];

/// Take and reset the six counters: `before_validation`, `before_create`, `before_save`,
/// `after_validation`, `after_create`, `after_save`.
#[must_use]
pub fn take_iris() -> [u32; 6] {
    std::array::from_fn(|i| IRIS[i].swap(0, Ordering::SeqCst))
}

/// Count a callback of the iris an eye has. Rails keeps the counters on the record, and the tests read
/// those of `eye.iris`: the save that lets the iris before it go counts on that one.
fn bump(i: usize, eye: Option<Id<Eye>>) {
    if eye.is_some() {
        IRIS[i].fetch_add(1, Ordering::SeqCst);
    }
}

/// `Eye`: `has_one :iris` (autosave through nested attributes).
#[model(table_name = "eyes")]
#[has_one(iris: Iris, foreign_key = eye_id, autosave)]
pub struct Eye {
    pub id: Id<Eye>,
}
crate::ser_model!(Eye);

/// `Iris`: `belongs_to :eye` (autosave), with a counter for every callback.
#[model(table_name = "iris", callbacks)]
#[belongs_to(eye: Eye, foreign_key = eye_id, autosave)]
pub struct Iris {
    pub id: Id<Iris>,
    pub eye_id: Option<Id<Eye>>,
    pub color: Option<String>,
}
crate::ser_model!(Iris);

impl Callbacks for Iris {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|iris| {
                bump(0, iris.get(Self::eye_id));
                Ok(())
            })
            .before_create(|iris| {
                bump(1, iris.get(Self::eye_id));
                Ok(())
            })
            .before_save(|iris| {
                bump(2, iris.get(Self::eye_id));
                Ok(())
            })
            .after_validation(|iris| {
                bump(3, iris.get(Self::eye_id));
                Ok(())
            })
            .after_create(|iris| {
                bump(4, iris.eye_id);
                Ok(())
            })
            .after_save(|iris| {
                bump(5, iris.eye_id);
                Ok(())
            });
    }
}

/// `Comment` counting its siblings in `after_save` (`post_comments_count`).
pub static POST_COMMENTS_COUNT: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);

#[model(table_name = "posts")]
#[has_many(comments: CountedComment, foreign_key = post_id)]
pub struct CountedPost {
    pub id: Id<CountedPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(CountedPost);

#[model(table_name = "comments", callbacks)]
pub struct CountedComment {
    pub id: Id<CountedComment>,
    pub post_id: Id<CountedPost>,
    pub body: String,
}
crate::ser_model!(CountedComment);

impl Callbacks for CountedComment {
    async fn after_write<E: Executor>(&self, _op: Op, db: &E) -> Result<()> {
        // `after_save { self.post_comments_count = post.comments.count }`
        let count = Self::filter(Self::post_id.eq(self.post_id))
            .count()
            .on(db)
            .await?;
        POST_COMMENTS_COUNT.store(count, Ordering::SeqCst);
        Ok(())
    }
}

/// `DestroyableAuthor`: `has_one :book, dependent: :destroy` over a book whose destroy halts.
#[model(table_name = "authors")]
#[has_one(book: UndestroyableBook, foreign_key = author_id, dependent = delete)]
pub struct DestroyableAuthor {
    pub id: Id<DestroyableAuthor>,
    pub name: String,
}
crate::ser_model!(DestroyableAuthor);

/// `UndestroyableBook`: `before_destroy :dont` (`throw :abort`).
#[model(table_name = "books", callbacks)]
pub struct UndestroyableBook {
    pub id: Id<UndestroyableBook, i32>,
    pub author_id: Option<Id<DestroyableAuthor>>,
}
crate::ser_model!(UndestroyableBook);

impl Callbacks for UndestroyableBook {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_destroy(|_| Err(Error::aborted::<Self>(Op::Delete)));
    }
}

/// `people` with `around_create :check_around`: after the yield the row is the stored one
/// (`changed?` is false, `id_in_database` is set).
#[model(table_name = "people", callbacks)]
pub struct AroundPerson {
    pub id: Id<AroundPerson>,
    pub first_name: String,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(AroundPerson);

impl Callbacks for AroundPerson {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.around_create(|_| {
            Ok(Box::new(|stored: Option<&Self>| {
                // `raise "id_in_database should not be nil"`: the stored row is the written one.
                if stored.is_none_or(|stored| stored.first_name.is_empty()) {
                    return Err(Error::aborted::<Self>(Op::Create));
                }
                Ok(())
            }))
        });
    }
}
