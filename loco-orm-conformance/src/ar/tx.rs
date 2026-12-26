//! Unit TX (D192): the models of `transactions_test.rb` and `transaction_callbacks_test.rb`
//! that Rails configures per instance (`def @first.after_save_for_transaction`,
//! `@first.after_commit_block { .. }`). A callback is a function of the row, so the
//! per-instance behaviour is a [`Plan`] the test arms for the current thread: a
//! `#[tokio::test]` runs on its own thread and the commit callbacks run on the thread
//! that commits, so tests cannot see each other's plans.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use std::cell::RefCell;

use loco_orm::prelude::*;

/// What an armed commit or rollback callback does when it runs.
#[derive(Clone, Copy, Debug)]
pub enum Act {
    /// `raise "<message>"` (Rails `fail "boom"`, `raise error_class`).
    Raise(&'static str),
    /// `callbacks << record.id`.
    Push,
}

/// The per-instance callbacks of a test. `who` is the record's id; `None` is every record
/// (Rails arms a record that has no id yet).
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// `def @first.after_save_for_transaction; raise ".."; end`.
    pub raise_after_save: Option<&'static str>,
    /// `def @first.before_save_for_transaction; raise ActiveRecord::Rollback; end`.
    pub rollback_before_save: bool,
    /// `@first.before_commit_block { raise ".." }`.
    pub raise_before_commit: Option<&'static str>,
    /// `after_commit_block { .. }`.
    pub commit: Vec<(Option<i64>, Act)>,
    /// `after_rollback_block { .. }`.
    pub rollback: Vec<(Option<i64>, Act)>,
    /// The ids `Act::Push` recorded, in order.
    pub log: Vec<i64>,
    /// `def after_create_for_transaction; raise ..; end` on a subclass (D212): a create only.
    pub raise_after_create: Option<CreateRaise>,
}

/// What a `raise` in `after_create_for_transaction` is.
#[derive(Clone, Copy, Debug)]
pub enum CreateRaise {
    /// `raise ActiveRecord::RecordInvalid.new(Author.new)`.
    Invalid,
    /// `raise ActiveRecord::Rollback`.
    Rollback,
}

thread_local! {
    static PLAN: RefCell<Plan> = RefCell::new(Plan::default());
}

/// Arm the current test.
pub fn arm(plan: Plan) {
    PLAN.with(|p| *p.borrow_mut() = plan);
}

/// The ids `Act::Push` recorded, taken (Rails' `callbacks` array).
#[must_use]
pub fn take_log() -> Vec<i64> {
    PLAN.with(|p| std::mem::take(&mut p.borrow_mut().log))
}

fn run(list: &[(Option<i64>, Act)], id: i64, log: &mut Vec<i64>) -> Result<()> {
    for (who, act) in list {
        if who.is_none() || *who == Some(id) {
            match act {
                Act::Raise(message) => return Err(Error::Configuration((*message).to_owned())),
                Act::Push => log.push(id),
            }
        }
    }
    Ok(())
}

/// `TransactionCallbacksTest::TopicWithCallbacks` and the `Topic` of `transactions_test.rb`,
/// with every column of `topics` (the oracle compares a record by all its attributes).
#[model(table_name = "topics", callbacks)]
#[has_many(replies: TxReply, foreign_key = parent_id)]
pub struct TxTopic {
    pub id: Id<TxTopic>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    pub content: Option<String>,
    pub important: Option<String>,
    pub binary_content: Option<Vec<u8>>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[column(default)]
    pub unique_replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TxTopic);

impl Callbacks for TxTopic {
    #[allow(
        clippy::option_if_let_else,
        reason = "the explicit match mirrors the Rails branch being ported"
    )]
    fn callbacks(chain: &mut loco_orm::write::callbacks::Chain<Self>) {
        chain.before_save(|_draft| {
            if PLAN.with(|p| p.borrow().rollback_before_save) {
                return Err(Error::RolledBack);
            }
            Ok(())
        });
        chain.try_before_commit(
            |_row, _op| match PLAN.with(|p| p.borrow().raise_before_commit) {
                Some(message) => Err(Error::Configuration(message.to_owned())),
                None => Ok(()),
            },
        );
        chain.try_after_commit(|row, _op| {
            PLAN.with(|p| {
                let mut p = p.borrow_mut();
                let list = p.commit.clone();
                run(&list, *row.id.get(), &mut p.log)
            })
        });
        chain.try_after_rollback(|row, _op| {
            PLAN.with(|p| {
                let mut p = p.borrow_mut();
                let list = p.rollback.clone();
                run(&list, *row.id.get(), &mut p.log)
            })
        });
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Create {
            match PLAN.with(|p| p.borrow().raise_after_create) {
                Some(CreateRaise::Invalid) => {
                    let mut errors = loco_orm::error::ValidationErrors::new();
                    errors.add_base("author", "is invalid");
                    return Err(Error::Validation(errors));
                }
                Some(CreateRaise::Rollback) => return Err(Error::RolledBack),
                None => {}
            }
        }
        if (op == Op::Create || op == Op::Update)
            && let Some(message) = PLAN.with(|p| p.borrow().raise_after_save)
        {
            return Err(Error::Configuration(message.to_owned()));
        }
        Ok(())
    }
}

thread_local! {
    static EVENTS: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
}

/// What `TxReply`'s commit callback recorded (Rails' per-instance `history`), taken.
#[must_use]
pub fn take_events() -> Vec<&'static str> {
    EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

/// `TransactionCallbacksTest::ReplyWithCallbacks`: `validates_presence_of :content` and
/// `after_commit :do_after_commit, on: :create`.
#[model(table_name = "topics", callbacks)]
pub struct TxReply {
    pub id: Id<TxReply>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    #[validate(presence)]
    pub content: Option<String>,
    pub important: Option<String>,
    pub binary_content: Option<Vec<u8>>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[column(default)]
    pub unique_replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TxReply);

thread_local! {
    /// `save_on_after_create`: armed or not, and how often the hook has saved.
    static RESAVE: std::cell::Cell<(bool, usize)> = const { std::cell::Cell::new((false, 0)) };
}

/// Rails `reply.save_on_after_create = on`, for the replies of this thread; answers how often the
/// hook saved since it was last set.
pub fn save_replies_on_create(on: bool) -> usize {
    RESAVE.replace((on, 0)).1
}

impl Callbacks for TxReply {
    /// `after_create { save! if save_on_after_create }`.
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        let (armed, saves) = RESAVE.get();
        if armed && op == Op::Create {
            self.clone().change().update_in_hook().on(db).await?;
            RESAVE.set((armed, saves + 1));
        }
        Ok(())
    }

    fn after_commit(&self, op: Op) {
        if op == Op::Create {
            EVENTS.with(|e| e.borrow_mut().push("commit_on_create"));
        }
    }
}

thread_local! {
    static HISTORY: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// What `TopicWithTitleHistory`'s commit callbacks recorded (`history`), taken.
#[must_use]
pub fn take_history() -> Vec<String> {
    HISTORY.with(|h| std::mem::take(&mut *h.borrow_mut()))
}

/// `TransactionCallbacksTest::TopicWithTitleHistory`: `after_create_commit`,
/// `after_update_commit` and `after_destroy_commit` each record the title.
#[model(table_name = "topics", callbacks)]
pub struct TopicWithTitleHistory {
    pub id: Id<TopicWithTitleHistory>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    pub content: Option<String>,
    pub important: Option<String>,
    pub binary_content: Option<Vec<u8>>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[column(default)]
    pub unique_replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TopicWithTitleHistory);

impl Callbacks for TopicWithTitleHistory {
    fn after_commit(&self, op: Op) {
        let name = match op {
            Op::Create => "Created",
            Op::Update => "Updated",
            _ => "Destroyed",
        };
        let title = self
            .title
            .as_deref()
            .map_or_else(|| "nil".to_owned(), |t| format!("{t:?}"));
        HISTORY.with(|h| h.borrow_mut().push(format!("{name} (title = {title})")));
    }
}
