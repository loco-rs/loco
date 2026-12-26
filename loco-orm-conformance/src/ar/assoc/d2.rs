//! Unit D2 (D163): models for the dirty, persistence and transaction-callback rows that
//! `ar.rs` and the earlier units did not cover.
//!
//! Rails' per-instance `history` is a process-wide log here (a chain callback is a function of
//! the row), keyed by the record's id when a row tells instances apart.
#![allow(missing_docs)]

use std::sync::Mutex;

use loco_orm::prelude::*;

static ROWS: Mutex<Vec<(i64, String)>> = Mutex::new(Vec::new());

fn note(id: i64, event: &str, op: Op) {
    let op = match op {
        Op::Create => "create",
        Op::Update => "update",
        Op::Delete => "destroy",
        _ => "other",
    };
    ROWS.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((id, format!("{event}:{op}")));
}

/// Every commit and rollback the `D2Topic` rows heard since the last call, as `(id, "kind:op")`.
pub fn take_rows() -> Vec<(i64, String)> {
    std::mem::take(
        &mut *ROWS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// How many `kind` events (`"commit"` / `"rollback"`) the row `id` heard, of the log `rows`.
#[must_use]
pub fn count_of(rows: &[(i64, String)], id: i64, kind: &str) -> usize {
    rows.iter()
        .filter(|(row, event)| *row == id && event.split(':').next() == Some(kind))
        .count()
}

/// `TransactionCallbacksTest::TopicWithCallbacks` with a per-record history
/// (`@first.rollbacks`, `second.commits`).
#[model(table_name = "topics", callbacks)]
pub struct D2Topic {
    pub id: Id<D2Topic>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    #[column(default)]
    pub approved: Option<bool>,
}
crate::ser_model!(D2Topic);

impl Callbacks for D2Topic {
    fn after_commit(&self, op: Op) {
        note(*self.id.get(), "commit", op);
    }

    fn after_rollback(&self, op: Op) {
        note(*self.id.get(), "rollback", op);
    }
}

fn say(event: &str) {
    ROWS.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((0, event.to_owned()));
}

/// The names `say` recorded, in order (Rails' `topic.history` of symbols).
#[must_use]
pub fn take_names() -> Vec<String> {
    take_rows().into_iter().map(|(_, name)| name).collect()
}

/// `CallbacksOnMultipleActionsTest::TopicWithCallbacksOnMultipleActions` with its
/// `before_commit` (`transaction_callbacks_test.rb:605`). Commit callbacks run in reverse
/// registration order, so a create is `create_and_update` then `create_and_destroy`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "topics", callbacks)]
pub struct D2Multi {
    pub id: Id<D2Multi>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    #[column(default)]
    pub approved: Option<bool>,
}
crate::ser_model!(D2Multi);

impl Callbacks for D2Multi {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_commit(|_, _| say("before_commit"));
    }

    fn after_commit(&self, op: Op) {
        let events: &[&str] = match op {
            Op::Create => &["create_and_update", "create_and_destroy"],
            Op::Update => &["update_and_destroy", "create_and_update"],
            Op::Delete => &["update_and_destroy", "create_and_destroy"],
            _ => &[],
        };
        for event in events {
            say(event);
        }
    }
}

/// `TopicWithCallbacksOnDestroy` (`transaction_callbacks_test.rb:750`) with the
/// `after_rollback(on: :destroy)` that `test_rollback_on_multiple_deletions` reads.
#[model(table_name = "topics", callbacks)]
pub struct D2Destroy {
    pub id: Id<D2Destroy>,
    pub author_name: Option<String>,
}
crate::ser_model!(D2Destroy);

impl Callbacks for D2Destroy {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_commit_on(&[Op::Delete], |_, _| say("commit_on_destroy"));
        chain.after_rollback_on(&[Op::Delete], |_, _| say("rollback_on_destroy"));
    }
}

/// `Pirate` with Rails' `created_on` / `updated_on` stamps (`pirates`).
#[model(table_name = "pirates")]
pub struct StampedPirate {
    pub id: Id<StampedPirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    pub non_validated_parrot_id: Option<i32>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(StampedPirate);

/// `Person` with `followers_count` (`people`), for the partial-insert row.
#[model(table_name = "people", callbacks)]
pub struct CountedPerson {
    pub id: Id<CountedPerson>,
    pub first_name: String,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CountedPerson);

impl Callbacks for CountedPerson {}

/// `topics` whose `before_validation` writes `author_name` (`update_attribute :author_name,
/// "David"`) and whose `after_create` / `after_update` count what they saw.
#[model(table_name = "topics", callbacks)]
pub struct D2Named {
    pub id: Id<D2Named>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    pub author_name: Option<String>,
}
crate::ser_model!(D2Named);

impl Callbacks for D2Named {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.before_validation(|draft| {
            draft.set(Self::author_name, "David");
            Ok(())
        });
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        // `after_create :track_create` and `after_update :call_once` (a changed author name).
        if matches!(op, Op::Create | Op::Update) {
            say("call_once");
        }
        Ok(())
    }
}

/// `Minivan` with `attr_readonly :color` (`minivan.rb`).
#[model(table_name = "minivans")]
pub struct ReadonlyMinivan {
    #[primary_key]
    pub minivan_id: String,
    pub name: Option<String>,
    pub speedometer_id: Option<String>,
    #[column(readonly)]
    pub color: Option<String>,
}
crate::ser_model!(ReadonlyMinivan);
