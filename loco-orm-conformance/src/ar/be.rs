//! Unit BE (D395): the models of `add_cancelling_before_{destroy,save}_with_db_side_effect_to_topic`
//! (`transactions_test.rb`): a `before_*` callback that runs `Book.create` and then
//! `throw :abort`. The hook gets the executor of the write (`Callbacks::before_save_in`,
//! `before_destroy_in`), so the `Book` it creates is part of the write's transaction.
#![allow(missing_docs)]

use loco_orm::prelude::*;

use crate::schema::b::Book;

/// `Topic` with `before_save { Book.create; throw :abort }`.
#[model(table_name = "topics", callbacks)]
pub struct BeSaveTopic {
    pub id: Id<BeSaveTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl Callbacks for BeSaveTopic {
    async fn before_save_in<E: loco_orm::Primary>(
        _draft: &mut Draft<'_, Self>,
        op: Op,
        db: &E,
    ) -> Result<()> {
        Book::new().create().on(db).await?;
        Err(Error::aborted::<Self>(op))
    }
}

/// `Topic` with `before_destroy { Book.create; throw :abort }`.
#[model(table_name = "topics", callbacks)]
pub struct BeDestroyTopic {
    pub id: Id<BeDestroyTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl Callbacks for BeDestroyTopic {
    async fn before_destroy_in<E: loco_orm::Primary>(&self, db: &E) -> Result<()> {
        Book::new().create().on(db).await?;
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

thread_local! {
    static COMMITS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

thread_local! {
    static VALID: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// How `BeValidTopic`'s `after_commit_in` update ended (`"validation"`, `"saved"`), taken.
#[must_use]
pub fn take_valid_outcomes() -> Vec<&'static str> {
    VALID.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// What `BeCommitTopic`'s `after_commit` recorded (`history`), taken.
#[must_use]
pub fn take_commits() -> Vec<String> {
    COMMITS.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// `TopicWithCallbacks` with `add_transaction_execution_blocks` and
/// `after_commit_block(:create) { |r| r.save! }` (`transaction_callbacks_test.rb:215`): the
/// hook writes on the pool once the transaction committed (`after_commit_in`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "topics", callbacks)]
pub struct BeCommitTopic {
    pub id: Id<BeCommitTopic>,
    pub title: Option<String>,
}

impl Callbacks for BeCommitTopic {
    fn after_commit(&self, op: Op) {
        let name = match op {
            Op::Create => "commit_on_create",
            Op::Update => "commit_on_update",
            _ => "commit_on_destroy",
        };
        COMMITS.with(|c| c.borrow_mut().push(name.to_owned()));
    }

    async fn after_commit_in(&self, op: Op, db: &Db) -> Result<()> {
        if op == Op::Create {
            // Boxed: the update runs this hook again, and an async fn cannot contain itself.
            let write: std::pin::Pin<Box<dyn std::future::Future<Output = Result<_>> + Send + '_>> =
                Box::pin(self.clone().change().update().on(db).into_future());
            write.await?;
        }
        Ok(())
    }
}

/// `Class.new(TopicWithCallbacks) { validates :title, presence: true }` with
/// `after_commit { |r| r.update(title: nil) if r.persisted? }`
/// (`transaction_callbacks_test.rb:418`).
#[model(table_name = "topics", callbacks)]
pub struct BeValidTopic {
    pub id: Id<BeValidTopic>,
    #[validate(presence)]
    pub title: Option<String>,
}

impl Callbacks for BeValidTopic {
    async fn after_commit_in(&self, op: Op, db: &Db) -> Result<()> {
        if op == Op::Create {
            // Rails' `update` answers `false` when validation fails; it does not raise.
            let write: std::pin::Pin<Box<dyn std::future::Future<Output = Result<_>> + Send + '_>> =
                Box::pin(
                    self.clone()
                        .change()
                        .set(Self::title, None)
                        .update()
                        .on(db)
                        .into_future(),
                );
            match write.await {
                Err(Error::Validation(_)) => VALID.with(|c| c.borrow_mut().push("validation")),
                Ok(_) => VALID.with(|c| c.borrow_mut().push("saved")),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }
}

/// `TopicWithCallbacksOnMultipleActions` with
/// `before_commit(if: :update_title) { |r| r.update(title: "before commit title") }`
/// (`transaction_callbacks_test.rb:601`, `update_title` set).
#[model(table_name = "topics", callbacks)]
pub struct BeBeforeCommitTopic {
    pub id: Id<BeBeforeCommitTopic>,
    pub title: Option<String>,
}

impl Callbacks for BeBeforeCommitTopic {
    async fn before_commit_in(&self, _op: Op, db: &loco_orm::Transaction<'_>) -> Result<()> {
        self.clone()
            .change()
            .set(Self::title, "before commit title")
            .update()
            .on(db)
            .await?;
        Ok(())
    }
}

/// `Company` with the virtual `attribute :metadata, :json` (`base_test.rb:1599`, D404). The virtual
/// attribute is a `#[transient]` field: not a column, but listed by `Model::ATTRIBUTES`.
#[model(table_name = "companies", alias_attribute(new_name = "name"))]
pub struct BeAttrCompany {
    pub id: Id<BeAttrCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
    #[transient]
    pub metadata: String,
}

/// `Frog` (`after_save { with_lock { } }`): the hook takes a row lock on the row it just stored
/// (`Callbacks::after_write_in`, D404, `lock-in-hook`).
#[model(table_name = "frogs", callbacks)]
pub struct BeFrog {
    pub id: Id<BeFrog>,
    pub name: Option<String>,
}

impl Callbacks for BeFrog {
    async fn after_write_in<E: loco_orm::Primary + loco_orm::Lockable>(
        &self,
        _op: Op,
        db: &E,
    ) -> Result<()> {
        Self::query().lock().find(self.id).on(db).await?;
        Ok(())
    }
}

/// `transaction_without_primary_keys` (`transactions_test.rb`): a table with no primary key.
#[model(table_name = "transaction_without_primary_keys", primary_key = none)]
pub struct BeKeyless {
    pub thing_id: Option<i32>,
}

thread_local! {
    static ORDER: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Notes that `what` ran.
pub fn note_order(what: &'static str) {
    ORDER.with(|c| c.borrow_mut().push(what));
}

/// What [`note_order`] noted, in order, taken.
#[must_use]
pub fn take_order() -> Vec<&'static str> {
    ORDER.with(|c| std::mem::take(&mut *c.borrow_mut()))
}

/// `topic_model.after_commit { .. }` and `topic_model.after_rollback { .. }`
/// (`transaction_instrumentation_test.rb`).
#[model(table_name = "topics", callbacks)]
pub struct BeOrderTopic {
    pub id: Id<BeOrderTopic>,
    pub title: Option<String>,
}

impl Callbacks for BeOrderTopic {
    fn after_commit(&self, _op: Op) {
        note_order("after_commit");
    }

    fn after_rollback(&self, _op: Op) {
        note_order("after_rollback");
    }
}

/// `Topic` with `before_validation { Book.create; throw :abort }`: `before_save_in` is that hook too, it
/// runs before the rules. The name the test saves breaks the rule, so a hook that ran after it would
/// answer the rule's error instead.
#[model(table_name = "topics", callbacks)]
pub struct BeValidationTopic {
    pub id: Id<BeValidationTopic>,
    pub title: Option<String>,
    #[validate(length(maximum = 20))]
    pub author_name: Option<String>,
}

impl Callbacks for BeValidationTopic {
    async fn before_save_in<E: loco_orm::Primary>(
        _draft: &mut Draft<'_, Self>,
        op: Op,
        db: &E,
    ) -> Result<()> {
        Book::new().create().on(db).await?;
        Err(Error::aborted::<Self>(op))
    }
}
