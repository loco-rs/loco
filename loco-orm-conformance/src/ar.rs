//! Hand-written models for Active Record fixture ports.
//!
//! Used where the generated skeleton in [`crate::models`] cannot be used as it is.
//!
//! A skeleton is one `#[model]` per table with every `created_at`/`updated_at`
//! unmanaged and no `#[lock_version]`. A port that needs managed timestamps, or
//! a table the skeleton gets wrong, declares its own model here, over the same
//! table. The generated one stays the answer for everything else.
#![allow(missing_docs)]

use loco_orm::prelude::*;

// Module declarations (`pub mod x;`) live in the layer crates, not here: see
// `loco-orm-conformance/crates/ar*/src/lib.rs` and `research/orm-eval/coord/unit-common.md`
// ("Conformance crate layout"). Register a new `src/ar/<x>.rs` or `src/ar/assoc/<x>.rs` there.
/// `accounts`, without the 63-character `aaaa…` column.
///
/// The SQLite schema spells it with 64, so the skeleton's `SELECT` fails there. Rails' `Account` has no
/// `updated_at` writes in the ports that use it, so it stays unmanaged.
#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Account);

/// `minivans`, keyed on `minivan_id`.
///
/// Rails declares `self.primary_key = "minivan_id"` on a table that has no key
/// constraint, so the skeleton generator left it out.
#[model(table_name = "minivans")]
pub struct Minivan {
    #[primary_key]
    pub minivan_id: String,
    pub name: Option<String>,
    pub speedometer_id: Option<String>,
    pub color: Option<String>,
}
crate::ser_model!(Minivan);

/// `people`, with the optimistic lock and the timestamps managed.
///
/// Rails' `Person` locks on `lock_version` and stamps `created_at`/`updated_at`; the skeleton
/// leaves all three unmanaged. Only the columns the locking ports read are declared.
#[model(table_name = "people")]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    #[column(max_len = 1)]
    pub gender: Option<String>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Person);

/// Whether a `HaltedDeveloper` after-callback ran (Rails' `after_save_called`).
pub static HALTED_AFTER_CALLED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// `CallbackHaltedDeveloper` (`callbacks_test.rb:132`): `developers` with before hooks that halt.
///
/// Rails flags a *record* (`cancel_before_create = true`) and the flag is instance state; a
/// hook is a function of the row, so the flag is the value `"cancel"` in `first_name`: a
/// write that sets it (or a stored row that has it, for a delete) is halted. The
/// `after_*_called` readers are [`HALTED_AFTER_CALLED`].
#[model(table_name = "developers", callbacks)]
pub struct HaltedDeveloper {
    pub id: Id<HaltedDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(HaltedDeveloper);

impl Callbacks for HaltedDeveloper {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        if new.get(Self::first_name).as_deref() == Some("cancel") {
            return Err(Error::aborted::<Self>(Op::Create));
        }
        Ok(())
    }

    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        if changes.get(Self::first_name).as_deref() == Some("cancel") {
            return Err(Error::aborted::<Self>(Op::Update));
        }
        Ok(())
    }

    fn before_destroy(&self) -> Result<()> {
        if self.first_name.as_deref() == Some("cancel") {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        HALTED_AFTER_CALLED.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

/// `DeveloperWithCanceledCallbacks` (`callbacks_test.rb:72`): `before_save` and
/// `before_destroy` always `throw(:abort)`.
#[model(table_name = "developers", callbacks)]
pub struct CanceledDeveloper {
    pub id: Id<CanceledDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(CanceledDeveloper);

impl Callbacks for CanceledDeveloper {
    fn before_create(_new: &mut Draft<'_, Self>) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Create))
    }

    fn before_update(_changes: &mut Draft<'_, Self>) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Update))
    }

    fn before_destroy(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

/// What the commit callbacks saw, in order.
///
/// The `transaction_callbacks_test.rb` models record `"commit:update"`, `"rollback:create"`, ... A callback is a function of the row, so
/// Rails' per-instance `history` is this one list; the tests run one at a time.
pub static CALLBACK_EVENTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn record_event(kind: &str, op: Op) {
    let op = match op {
        Op::Create => "create",
        Op::Update => "update",
        Op::Delete => "destroy",
        _ => "other",
    };
    CALLBACK_EVENTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(format!("{kind}:{op}"));
}

/// Take the recorded events (Rails' `history`, `clear_history`).
pub fn take_events() -> Vec<String> {
    std::mem::take(
        &mut *CALLBACK_EVENTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
    )
}

/// Rails' `valid?` returning false and `throw :abort` are one halt: the marker is
/// `content == "abort"` on the changes of an update or on the stored row of a delete.
const HALT: &str = "abort";

macro_rules! topic_with_callbacks {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[model(table_name = "topics", callbacks)]
        pub struct $name {
            pub id: Id<$name>,
            #[column(max_len = 250)]
            pub title: Option<String>,
            pub author_name: Option<String>,
            pub content: Option<String>,
            #[column(default)]
            pub approved: Option<bool>,
        }
        crate::ser_model!($name);
    };
}

topic_with_callbacks! {
    /// `TopicWithCallbacks` (`transaction_callbacks_test.rb:29`).
    ///
    /// Every commit and rollback is
    /// recorded in [`CALLBACK_EVENTS`]; `content = "abort"` halts an update or a delete (Rails'
    /// `abort_before_update` / `abort_before_destroy` flags and a `valid?` that returns false).
    TopicWithCallbacks
}

impl Callbacks for TopicWithCallbacks {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        if changes.get(Self::content).as_deref() == Some(HALT) {
            return Err(Error::aborted::<Self>(Op::Update));
        }
        Ok(())
    }

    fn before_destroy(&self) -> Result<()> {
        if self.content.as_deref() == Some(HALT) {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }

    fn after_commit(&self, op: Op) {
        record_event("commit", op);
    }

    fn after_rollback(&self, op: Op) {
        record_event("rollback", op);
    }
}

topic_with_callbacks! {
    /// `TopicWithCallbacksOnMultipleActions` (`transaction_callbacks_test.rb:619`).
    ///
    /// Three
    /// `after_commit(on: [..])` callbacks. Rails runs commit callbacks in reverse order of
    /// declaration, so the events are what that order gives for each action.
    TopicOnMultipleActions
}

impl Callbacks for TopicOnMultipleActions {
    fn after_commit(&self, op: Op) {
        let events: &[&str] = match op {
            Op::Create => &["create_and_update", "create_and_destroy"],
            Op::Update => &["update_and_destroy", "create_and_update"],
            Op::Delete => &["update_and_destroy", "create_and_destroy"],
            _ => &[],
        };
        let mut log = CALLBACK_EVENTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        log.extend(events.iter().map(|e| (*e).to_owned()));
    }
}

topic_with_callbacks! {
    /// `TopicWithCallbacksOnDestroy` and `TopicWithCallbacksOnUpdate`.
    ///
    /// (`transaction_callbacks_test.rb:750`): `after_commit` on one action.
    TopicOnDestroyOrUpdate
}

impl Callbacks for TopicOnDestroyOrUpdate {
    fn after_commit(&self, op: Op) {
        record_event("commit", op);
    }
}

topic_with_callbacks! {
    /// `TopicWithCallbacksOnActionAndCondition` (`transaction_callbacks_test.rb:866`).
    ///
    /// `after_commit(on: [:create, :update], if: :run_callback?)`; the condition is
    /// evaluated, and recorded, first.
    TopicOnActionAndCondition
}

impl Callbacks for TopicOnActionAndCondition {
    fn after_commit(&self, op: Op) {
        if matches!(op, Op::Create | Op::Update) {
            let mut log = CALLBACK_EVENTS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            log.push("run_callback?".to_owned());
            log.push("create_or_update".to_owned());
        }
    }
}

/// The lock version a new `LockedCar` starts at.
#[must_use]
pub const fn locked_car_lock_version() -> i32 {
    0
}

/// `Car` with the optimistic lock and the timestamps managed (D741).
///
/// Rails' `Car` locks on `lock_version`; the skeleton leaves it a plain column. Only the columns
/// the dup ports read are declared.
#[model(table_name = "cars")]
pub struct LockedCar {
    pub id: Id<LockedCar>,
    pub name: Option<String>,
    #[lock_version]
    #[column(default, initial = locked_car_lock_version)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

/// `PersonWithCallbacks` (`transaction_callbacks_test.rb:569`): `people` with the lock.
#[model(table_name = "people", callbacks)]
pub struct PersonWithCallbacks {
    pub id: Id<PersonWithCallbacks>,
    pub first_name: String,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(PersonWithCallbacks);

impl Callbacks for PersonWithCallbacks {
    fn after_commit(&self, op: Op) {
        record_event("commit", op);
    }
}

/// `LegacyThing` with `set_locking_column :version` (`locking_test.rb`): the generated model
/// has no lock.
#[model(table_name = "legacy_things")]
pub struct LockedLegacyThing {
    pub id: Id<LockedLegacyThing>,
    pub tps_report_number: Option<i32>,
    #[lock_version]
    pub version: i32,
}
crate::ser_model!(LockedLegacyThing);

/// `LockWithoutDefault`: a nullable `lock_version` with no default.
#[model(table_name = "lock_without_defaults")]
pub struct LockedWithoutDefault {
    pub id: Id<LockedWithoutDefault>,
    pub title: Option<String>,
    #[lock_version]
    pub lock_version: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(LockedWithoutDefault);

/// `LockWithCustomColumnWithoutDefault`: the same with `custom_lock_version`.
#[model(table_name = "lock_without_defaults_cust")]
pub struct LockedWithCustomColumn {
    pub id: Id<LockedWithCustomColumn>,
    pub title: Option<String>,
    #[lock_version]
    pub custom_lock_version: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(LockedWithCustomColumn);

/// Rails models with associations (unit Q5), over the same tables as the skeletons.
///
/// Keys are typed (`Id<Company>`), not the skeleton's bare integers, because a relation joins
/// on them. Associations are the Rails models' own (`models/{company,account,post,comment,
/// developer,project}.rb`), restricted to what a port reads. STI is not provided (R05): `Firm`,
/// `Client` and `DependentFirm` are `Company` here, and a port that reads one filters on
/// `Company::type_`. `has_and_belongs_to_many` is a keyless join model; the macro does not
/// accept `through` yet, so a port that needs one is a recorded gap.
pub mod assoc {
    use loco_orm::prelude::*;
    use loco_orm::Model;

    /// `Company` with the associations of `Firm` / `DependentFirm` (`company.rb`).
    ///
    /// `account` is `has_one :account, foreign_key: "firm_id"`; `companies` is
    /// `has_many :companies, foreign_key: "client_of"`; `contracts` is the join to developers.
    #[model(table_name = "companies")]
    #[has_one(account: Account, foreign_key = firm_id)]
    #[has_many(companies: Company, foreign_key = client_of)]
    #[has_many(contracts: Contract, foreign_key = company_id)]
    // Unit E2: `Firm#clients` (`firm_id`) and `Firm#clients_of_firm` (`client_of`), as `Client` rows.
    #[has_many(clients: Client, foreign_key = firm_id)]
    #[has_many(clients_of_firm: Client, foreign_key = client_of)]
    // `clients_sorted_desc`: `has_many :clients_sorted_desc, -> { order "id DESC" }, class_name: "Client"`.
    #[has_many(clients_sorted_desc: Client, foreign_key = firm_id, scope = |q| q.order(Client::id.desc()))]
    pub struct Company {
        pub id: Id<Company>,
        #[column(name = "type")]
        pub type_: Option<String>,
        pub firm_id: Option<i64>,
        pub firm_name: Option<String>,
        pub name: Option<String>,
        pub client_of: Option<Id<Company>>,
        #[column(default)]
        pub rating: Option<i64>,
        pub account_id: Option<i32>,
        #[column(default)]
        pub description: Option<String>,
        #[column(default)]
        pub status: Option<i32>,
    }
    crate::ser_model!(Company);

    /// `Account` (`account.rb`): `belongs_to :firm, class_name: "Company"`.
    #[model(table_name = "accounts")]
    #[belongs_to(firm: Company)]
    pub struct Account {
        pub id: Id<Account>,
        pub firm_id: Option<Id<Company>>,
        pub firm_name: Option<String>,
        pub credit_limit: Option<i32>,
        pub status: Option<String>,
        #[timestamp(none)]
        pub updated_at: Option<NaiveDateTime>,
    }
    crate::ser_model!(Account);

    /// `Contract` (`contract.rb`): the join between `Company` and `Developer`.
    #[model(table_name = "contracts")]
    #[belongs_to(company: Company)]
    #[belongs_to(developer: Developer)]
    pub struct Contract {
        pub id: Id<Contract>,
        pub developer_id: Option<Id<Developer>>,
        pub company_id: Option<Id<Company>>,
        pub metadata: Option<String>,
        #[column(name = "count")]
        pub count_: Option<i32>,
    }
    crate::ser_model!(Contract);

    /// `Author` (`author.rb`): `has_many :posts`.
    #[model(table_name = "authors")]
    #[has_many(posts: Post, foreign_key = author_id)]
    pub struct Author {
        pub id: Id<Author>,
        pub name: String,
        pub author_address_id: Option<i64>,
        pub author_address_extra_id: Option<i64>,
        pub organization_id: Option<String>,
        pub owned_essay_id: Option<String>,
        pub published_author_id: Option<i32>,
    }
    crate::ser_model!(Author);

    /// `Post` (`post.rb`): `belongs_to :author`, `has_many :comments`.
    #[model(table_name = "posts", wire)]
    #[belongs_to(author: Author)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    pub struct Post {
        pub id: Id<Post>,
        pub author_id: Option<Id<Author>>,
        pub title: String,
        pub body: String,
        #[column(name = "type")]
        pub type_: Option<String>,
        #[column(default)]
        pub legacy_comments_count: Option<i32>,
        #[column(default)]
        pub taggings_with_delete_all_count: Option<i32>,
        #[column(default)]
        pub taggings_with_destroy_count: Option<i32>,
        #[column(default)]
        pub tags_count: Option<i32>,
        #[column(default)]
        pub indestructible_tags_count: Option<i32>,
        #[column(default)]
        pub tags_with_destroy_count: Option<i32>,
        #[column(default)]
        pub tags_with_nullify_count: Option<i32>,
        pub deleted_at: Option<NaiveDateTime>,
    }
    crate::ser_model!(Post);

    /// `Comment` (`comment.rb`): `belongs_to :post`.
    #[model(table_name = "comments")]
    #[belongs_to(post: Post)]
    pub struct Comment {
        pub id: Id<Comment>,
        pub post_id: Id<Post>,
        pub body: String,
        #[column(name = "type")]
        pub type_: Option<String>,
        #[column(default)]
        pub label: Option<i32>,
        #[column(default)]
        pub tags_count: Option<i32>,
        #[column(default)]
        pub children_count: Option<i32>,
        pub parent_id: Option<i32>,
        pub author_type: Option<String>,
        pub author_id: Option<i64>,
        pub resource_id: Option<String>,
        pub resource_type: Option<String>,
        pub origin_id: Option<i32>,
        pub origin_type: Option<String>,
        pub developer_id: Option<i32>,
        #[timestamp(none)]
        pub updated_at: Option<NaiveDateTime>,
        pub deleted_at: Option<NaiveDateTime>,
        pub comments: Option<i32>,
        pub company: Option<i32>,
    }
    crate::ser_model!(Comment);

    /// `Developer` (`developer.rb`): `has_and_belongs_to_many :projects`, as a join model.
    #[model(table_name = "developers")]
    #[has_many(developers_projects: DevelopersProject, foreign_key = developer_id)]
    #[has_many(contracts: Contract, foreign_key = developer_id)]
    pub struct Developer {
        pub id: Id<Developer>,
        pub name: Option<String>,
        pub first_name: Option<String>,
        #[column(default)]
        pub salary: Option<i32>,
        pub firm_id: Option<i64>,
        pub mentor_id: Option<i32>,
        pub legacy_created_at: Option<NaiveDateTime>,
        pub legacy_updated_at: Option<NaiveDateTime>,
        pub legacy_created_on: Option<NaiveDateTime>,
        pub legacy_updated_on: Option<NaiveDateTime>,
    }
    crate::ser_model!(Developer);

    /// `Project` (`project.rb`): `has_and_belongs_to_many :developers`, as a join model.
    #[model(table_name = "projects")]
    #[has_many(developers_projects: DevelopersProject, foreign_key = project_id)]
    pub struct Project {
        pub id: Id<Project>,
        pub name: Option<String>,
        #[column(name = "type")]
        pub type_: Option<String>,
        pub firm_id: Option<i64>,
        pub mentor_id: Option<i32>,
    }
    crate::ser_model!(Project);

    /// The `developers_projects` join table: no primary key, so neither side can `has_many` it
    /// as a keyed model; it is reached by its two `belongs_to`.
    #[model(table_name = "developers_projects", primary_key = none)]
    #[belongs_to(developer: Developer)]
    #[belongs_to(project: Project)]
    pub struct DevelopersProject {
        pub developer_id: Id<Developer>,
        pub project_id: Id<Project>,
        pub joined_on: Option<Date>,
        #[column(default)]
        pub access_level: Option<i32>,
    }
    crate::ser_model!(DevelopersProject);

    // ==== Unit E1: associations ports (belongs_to, has_one, has_many, eager) ====
    // Everything below belongs to unit E1; unit W2e edits other models in this file.

    /// Reads a `companies` row as Rails does: `enum :status, [:active, :suspended]` and the
    /// virtual `attribute :metadata, :json` of `Company` (`models/company.rb`), neither of
    /// which is a column loco-orm reads. Use it where a whole `Company`/`Firm`/`Client`
    /// record is compared.
    #[allow(
        clippy::too_long_first_doc_paragraph,
        reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
    )]
    pub struct AsRails<'a, M>(pub &'a M);

    impl<M: Model> crate::ser::Ser for AsRails<'_, M> {
        fn ser(&self) -> serde_json::Value {
            let mut v = crate::ser::record(self.0);
            if let Some(attrs) = v["attributes"].as_object_mut() {
                if attrs.contains_key("credit_limit") {
                    // `accounts` has a 64-character column SQLite cannot name here.
                    let width =
                        if crate::oracle::Dialect::current() == crate::oracle::Dialect::Postgres {
                            63
                        } else {
                            64
                        };
                    attrs.insert("a".repeat(width), serde_json::Value::Null);
                    return v;
                }
                // `ser::record` already prints an integer enum by name.
                let status = match attrs.get("status").and_then(serde_json::Value::as_i64) {
                    Some(0) => serde_json::json!("active"),
                    Some(1) => serde_json::json!("suspended"),
                    _ => attrs
                        .get("status")
                        .cloned()
                        .unwrap_or(serde_json::Value::Null),
                };
                attrs.insert("status".into(), status);
                attrs.insert("metadata".into(), serde_json::Value::Null);
            }
            v
        }
    }

    /// `Client < Company` (`company.rb`). STI is not provided (R05): this is the `companies`
    /// table, and a port that needs the `type = 'Client'` rows filters on `type_`.
    ///
    /// `firm_with_other_name` and `firm_with_condition` (`where "1 = ?", 1`) are `firm`: the
    /// same key, and a condition that is always true. `firm_with_primary_key` needs the
    /// `primary_key` option (GAPS-PP `relation-through`).
    #[model(table_name = "companies")]
    #[belongs_to(firm: Company, foreign_key = client_of)]
    #[belongs_to(firm_with_basic_id: Company, foreign_key = firm_id)]
    #[belongs_to(account: Account)]
    pub struct Client {
        pub id: Id<Client>,
        #[column(name = "type")]
        pub type_: Option<String>,
        pub firm_id: Option<Id<Company>>,
        pub firm_name: Option<String>,
        pub name: Option<String>,
        pub client_of: Option<Id<Company>>,
        #[column(default)]
        pub rating: Option<i64>,
        pub account_id: Option<Id<Account>>,
        #[column(default)]
        pub description: Option<String>,
        #[column(default)]
        pub status: Option<i32>,
    }
    crate::ser_model!(Client);

    /// `Ship` (`ship.rb`), without its `has_many :treasures, counter_cache` side.
    #[model(table_name = "ships")]
    pub struct Ship {
        pub id: Id<Ship>,
        pub name: Option<String>,
        #[column(default)]
        pub treasures_count: Option<i32>,
    }
    crate::ser_model!(Ship);

    /// `Treasure` (`treasure.rb`): `belongs_to :ship` (no `counter_cache` option).
    #[model(table_name = "treasures")]
    #[belongs_to(ship: Ship)]
    pub struct Treasure {
        pub id: Id<Treasure>,
        pub name: Option<String>,
        pub ship_id: Option<Id<Ship>>,
    }
    crate::ser_model!(Treasure);

    /// `Invoice` (`invoice.rb`): `updated_at` is the column a child's `touch` moves.
    #[model(table_name = "invoices")]
    pub struct Invoice {
        pub id: Id<Invoice>,
        #[column(default)]
        pub balance: Option<i32>,
        #[timestamp(updated)]
        pub updated_at: Option<NaiveDateTime>,
    }
    crate::ser_model!(Invoice);

    /// `LineItem` (`line_item.rb`): `belongs_to :invoice, touch: true`.
    #[model(table_name = "line_items")]
    #[belongs_to(invoice: Invoice, touch)]
    pub struct LineItem {
        pub id: Id<LineItem>,
        pub invoice_id: Option<Id<Invoice>>,
        pub amount: Option<i32>,
    }
    crate::ser_model!(LineItem);

    /// `Record` (`record.rb`): a model whose name is a loco-orm word.
    #[model(table_name = "records")]
    pub struct RecordRow {
        pub id: Id<RecordRow>,
    }
    crate::ser_model!(RecordRow);

    /// `Column` (`column.rb`): `belongs_to :record`.
    #[model(table_name = "columns")]
    #[belongs_to(record: RecordRow)]
    pub struct ColumnRow {
        pub id: Id<ColumnRow>,
        pub record_id: Option<Id<RecordRow>>,
    }
    crate::ser_model!(ColumnRow);

    // ==== Unit T1: through models (has_one / has_many through ports) ====
    // Everything in `t1` belongs to unit T1. It is a module of its own because it declares
    // second models over tables the blocks above already use (`Author`, `Post`, `Comment`):
    // the names are Rails' class names, which a whole-record comparison reads.

    /// T1 through models. Associations are the Rails models' own
    /// (`models/{member,club,sponsor,member_detail,minivan,speedometer,...}.rb`), restricted to
    /// what a port reads. A relation's own scope lambda is not declared (GAPS-PP
    /// `association-scope`); STI subclasses are the base table (R05).
    #[allow(
        clippy::too_long_first_doc_paragraph,
        reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
    )]
    pub mod t1 {
        use loco_orm::prelude::*;

        /// `Member` (`member.rb`): `has_one :sponsor, as: :sponsorable`, `has_one :sponsor_club,
        /// through: :sponsor`, `belongs_to :member_type`, `has_one :member_detail`.
        #[model(table_name = "members")]
        #[has_one(sponsor: Sponsor, as = sponsorable)]
        #[has_one(sponsor_club: Club, through = sponsor)]
        #[has_one(member_detail: MemberDetail)]
        #[belongs_to(member_type: MemberType)]
        pub struct Member {
            pub id: Id<Member>,
            pub name: Option<String>,
            pub member_type_id: Option<Id<MemberType>>,
            pub admittable_type: Option<String>,
            pub admittable_id: Option<i64>,
        }
        crate::ser_model!(Member);

        /// `MemberType` (`member_type.rb`).
        #[model(table_name = "member_types")]
        pub struct MemberType {
            pub id: Id<MemberType>,
            pub name: Option<String>,
        }
        crate::ser_model!(MemberType);

        /// `Organization` (`organization.rb`).
        #[model(table_name = "organizations")]
        pub struct Organization {
            pub id: Id<Organization>,
            pub name: Option<String>,
        }
        crate::ser_model!(Organization);

        /// `MemberDetail` (`member_detail.rb`): `belongs_to :member`, `has_one :member_type,
        /// through: :member`.
        #[model(table_name = "member_details")]
        #[belongs_to(member: Member)]
        #[belongs_to(organization: Organization)]
        #[has_one(member_type: MemberType, through = member)]
        pub struct MemberDetail {
            pub id: Id<MemberDetail>,
            pub member_id: Option<Id<Member>>,
            pub organization_id: Option<Id<Organization>>,
            pub extra_data: Option<String>,
        }
        crate::ser_model!(MemberDetail);

        /// `Club` (`club.rb`): `has_one :sponsor`, `has_one :sponsored_member, through: :sponsor,
        /// source: :sponsorable, source_type: :Member`.
        #[model(table_name = "clubs")]
        #[has_one(sponsor: Sponsor)]
        #[has_one(sponsored_member: Member, through = sponsor, source = sponsorable, source_type = Member)]
        pub struct Club {
            pub id: Id<Club>,
            pub name: Option<String>,
            pub category_id: Option<i32>,
        }
        crate::ser_model!(Club);

        /// `Sponsor` (`sponsor.rb`): `belongs_to :sponsor_club, foreign_key: "club_id"`,
        /// `belongs_to :sponsorable, polymorphic: true`. The columns are nullable in the table;
        /// an optional `#[polymorphic]` is not built, and the fixtures set them.
        #[allow(
            clippy::too_long_first_doc_paragraph,
            reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
        )]
        #[model(table_name = "sponsors")]
        #[belongs_to(sponsor_club: Club, foreign_key = club_id)]
        pub struct Sponsor {
            pub id: Id<Sponsor>,
            pub club_id: Option<Id<Club>>,
            #[polymorphic(Member, Author)]
            pub sponsorable: Sponsorable,
            pub sponsor_type: Option<String>,
            pub sponsor_id: Option<i64>,
        }
        crate::ser_model!(Sponsor);

        /// `Author` (`author.rb`), only as a target of `sponsorable`.
        #[model(table_name = "authors")]
        pub struct Author {
            pub id: Id<Author>,
            pub name: String,
            pub author_address_id: Option<i64>,
            pub author_address_extra_id: Option<i64>,
            pub organization_id: Option<String>,
            pub owned_essay_id: Option<String>,
            pub published_author_id: Option<i32>,
        }
        crate::ser_model!(Author);

        /// `Minivan` (`minivan.rb`): `belongs_to :speedometer`, `has_one :dashboard, through:
        /// :speedometer`; keyed on `minivan_id`.
        #[model(table_name = "minivans")]
        #[belongs_to(speedometer: Speedometer)]
        #[has_one(dashboard: Dashboard, through = speedometer)]
        pub struct Minivan {
            #[primary_key]
            pub minivan_id: String,
            pub name: Option<String>,
            pub speedometer_id: Option<String>,
            pub color: Option<String>,
        }
        crate::ser_model!(Minivan);

        /// `Speedometer` (`speedometer.rb`): `belongs_to :dashboard`; keyed on `speedometer_id`.
        #[model(table_name = "speedometers")]
        #[belongs_to(dashboard: Dashboard)]
        pub struct Speedometer {
            #[primary_key]
            pub speedometer_id: String,
            pub name: Option<String>,
            pub dashboard_id: Option<String>,
        }
        crate::ser_model!(Speedometer);

        /// `Dashboard` (`dashboard.rb`): keyed on `dashboard_id`.
        #[model(table_name = "dashboards")]
        pub struct Dashboard {
            #[primary_key]
            pub dashboard_id: String,
            pub name: Option<String>,
        }
        crate::ser_model!(Dashboard);

        /// `has_many_through_associations_test.rb` models. A relation's own scope lambda is
        /// not declared (GAPS-PP `association-scope`), and `Post#categories` is a
        /// `has_and_belongs_to_many` (not built).
        pub mod hmt {
            use loco_orm::prelude::*;

            /// `Person` (`person.rb`): `readers`, `posts through readers`, `jobs through
            /// references`, `agents` and `agents_of_agents` over `primary_contact_id`.
            #[model(table_name = "people")]
            #[has_many(readers: Reader, foreign_key = person_id)]
            #[has_many(posts: Post, through = readers, source = post)]
            #[has_many(references: Reference, foreign_key = person_id)]
            #[has_many(jobs: Job, through = references, source = job)]
            #[has_many(agents: Person, foreign_key = primary_contact_id)]
            #[has_many(agents_of_agents: Person, through = agents, source = agents)]
            pub struct Person {
                pub id: Id<Person>,
                pub first_name: String,
                pub primary_contact_id: Option<i64>,
                #[column(max_len = 1)]
                pub gender: Option<String>,
                pub number1_fan_id: Option<i64>,
                #[column(default)]
                pub lock_version: i32,
                pub comments: Option<String>,
                #[column(default)]
                pub followers_count: Option<i32>,
                #[column(default)]
                pub friends_too_count: Option<i32>,
                pub best_friend_id: Option<i64>,
                pub best_friend_of_id: Option<i64>,
                #[column(default)]
                pub insures: i32,
                pub born_at: Option<NaiveDateTime>,
                #[column(default)]
                pub cars_count: Option<i32>,
                #[timestamp(created)]
                pub created_at: NaiveDateTime,
                #[timestamp(updated)]
                pub updated_at: NaiveDateTime,
            }
            crate::ser_model!(Person);

            /// `Reader` (`reader.rb`): `belongs_to :post`, `belongs_to :person`.
            #[model(table_name = "readers")]
            #[belongs_to(post: Post)]
            #[belongs_to(person: Person)]
            pub struct Reader {
                pub id: Id<Reader>,
                pub post_id: Id<Post>,
                pub person_id: Id<Person>,
                #[column(default)]
                pub skimmer: Option<bool>,
                pub first_post_id: Option<i32>,
            }
            crate::ser_model!(Reader);

            /// `Post` (`post.rb`): `belongs_to :author`, `has_many :author_favorites, through:
            /// :author`, `has_many :author_categorizations, through: :author, source:
            /// :categorizations`.
            #[model(table_name = "posts")]
            #[belongs_to(author: Author)]
            #[has_many(author_favorites: AuthorFavorite, through = author, source = author_favorites)]
            #[has_many(author_categorizations: Categorization, through = author, source = categorizations)]
            #[has_many(comments: PostComment, foreign_key = post_id)]
            pub struct Post {
                pub id: Id<Post>,
                pub author_id: Option<Id<Author>>,
                pub title: String,
                pub body: String,
                #[column(name = "type")]
                pub type_: Option<String>,
                #[column(default)]
                pub legacy_comments_count: Option<i32>,
                #[column(default)]
                pub taggings_with_delete_all_count: Option<i32>,
                #[column(default)]
                pub taggings_with_destroy_count: Option<i32>,
                #[column(default)]
                pub tags_count: Option<i32>,
                #[column(default)]
                pub indestructible_tags_count: Option<i32>,
                #[column(default)]
                pub tags_with_destroy_count: Option<i32>,
                #[column(default)]
                pub tags_with_nullify_count: Option<i32>,
                pub deleted_at: Option<NaiveDateTime>,
            }
            crate::ser_model!(Post);

            /// The `comments` side of `Post` that `posts_with_comments_sorted_by_comment_id`
            /// joins (`includes(:comments)`), restricted to its key.
            #[model(table_name = "comments")]
            pub struct PostComment {
                pub id: Id<PostComment>,
                pub post_id: Id<Post>,
            }
            crate::ser_model!(PostComment);

            /// `Author` (`author.rb`): `categorizations`, `categories through categorizations`,
            /// `author_favorites`.
            #[model(table_name = "authors")]
            #[has_many(categorizations: Categorization, foreign_key = author_id)]
            #[has_many(categories: Category, through = categorizations, source = category)]
            #[has_many(author_favorites: AuthorFavorite, foreign_key = author_id)]
            pub struct Author {
                pub id: Id<Author>,
                pub name: String,
                pub author_address_id: Option<i64>,
                pub author_address_extra_id: Option<i64>,
                pub organization_id: Option<String>,
                pub owned_essay_id: Option<String>,
                pub published_author_id: Option<i32>,
            }
            crate::ser_model!(Author);

            /// `AuthorFavorite` (`author_favorite.rb`): `belongs_to :author`.
            #[model(table_name = "author_favorites")]
            #[belongs_to(author: Author)]
            pub struct AuthorFavorite {
                pub id: Id<AuthorFavorite>,
                pub author_id: Option<Id<Author>>,
                pub favorite_author_id: Option<i32>,
            }
            crate::ser_model!(AuthorFavorite);

            /// `Category` (`category.rb`): `categorizations`, `authors through categorizations`.
            #[model(table_name = "categories")]
            #[has_many(categorizations: Categorization, foreign_key = category_id)]
            #[has_many(authors: Author, through = categorizations, source = author)]
            pub struct Category {
                pub id: Id<Category>,
                pub name: String,
                #[column(name = "type")]
                pub type_: Option<String>,
                pub categorizations_count: Option<i32>,
            }
            crate::ser_model!(Category);

            /// `Categorization` (`categorization.rb`).
            #[model(table_name = "categorizations")]
            #[belongs_to(category: Category)]
            #[belongs_to(author: Author)]
            #[belongs_to(post: Post)]
            pub struct Categorization {
                pub id: Id<Categorization>,
                pub category_id: Option<Id<Category>>,
                pub named_category_name: Option<String>,
                pub post_id: Option<Id<Post>>,
                pub author_id: Option<Id<Author>>,
                pub special: Option<bool>,
            }
            crate::ser_model!(Categorization);

            /// `Reference` (`reference.rb`): `belongs_to :person`, `belongs_to :job`.
            #[model(table_name = "references")]
            #[belongs_to(person: Person)]
            #[belongs_to(job: Job)]
            pub struct Reference {
                pub id: Id<Reference>,
                pub person_id: Option<Id<Person>>,
                pub job_id: Option<Id<Job>>,
                pub favorite: Option<bool>,
                #[column(default)]
                pub lock_version: Option<i32>,
            }
            crate::ser_model!(Reference);

            /// `Job` (`job.rb`): `has_many :references`, `has_many :people, through: :references`.
            #[model(table_name = "jobs")]
            #[has_many(references: Reference, foreign_key = job_id)]
            #[has_many(people: Person, through = references, source = person)]
            pub struct Job {
                pub id: Id<Job>,
                pub ideal_reference_id: Option<i32>,
            }
            crate::ser_model!(Job);

            /// `Owner` (`owner.rb`), keyed on `owner_id`: `pets`, `toys through pets`.
            #[model(table_name = "owners")]
            #[has_many(pets: Pet, foreign_key = owner_id)]
            #[has_many(toys: Toy, through = pets, source = toys)]
            pub struct Owner {
                #[primary_key]
                pub owner_id: Id<Owner>,
                pub name: Option<String>,
                #[timestamp(none)]
                pub updated_at: Option<NaiveDateTime>,
                pub happy_at: Option<NaiveDateTime>,
                pub essay_id: Option<String>,
            }
            crate::ser_model!(Owner);

            /// `Pet` (`pet.rb`), keyed on `pet_id`: `belongs_to :owner`, `has_many :toys`.
            #[model(table_name = "pets")]
            #[belongs_to(owner: Owner, foreign_key = owner_id)]
            #[has_many(toys: Toy, foreign_key = pet_id)]
            pub struct Pet {
                #[primary_key]
                pub pet_id: Id<Pet>,
                pub name: Option<String>,
                pub owner_id: Option<Id<Owner>>,
                #[column(name = "integer")]
                pub integer_: Option<i32>,
                #[timestamp(created)]
                pub created_at: NaiveDateTime,
                #[timestamp(updated)]
                pub updated_at: NaiveDateTime,
            }
            crate::ser_model!(Pet);

            /// `Toy` (`toy.rb`), keyed on `toy_id`: `belongs_to :pet`.
            #[model(table_name = "toys")]
            #[belongs_to(pet: Pet, foreign_key = pet_id)]
            pub struct Toy {
                #[primary_key]
                pub toy_id: Id<Toy>,
                pub name: Option<String>,
                pub pet_id: Option<Id<Pet>>,
                #[column(name = "integer")]
                pub integer_: Option<i32>,
                #[timestamp(created)]
                pub created_at: NaiveDateTime,
                #[timestamp(updated)]
                pub updated_at: NaiveDateTime,
            }
            crate::ser_model!(Toy);

            /// `Book` (`book.rb`): `has_many :subscriptions`, `has_many :subscribers, through:
            /// :subscriptions`. Only the columns the ports read are declared.
            #[model(table_name = "books")]
            #[has_many(subscriptions: Subscription, foreign_key = book_id)]
            #[has_many(subscribers: Subscriber, through = subscriptions, source = subscriber)]
            pub struct Book {
                pub id: Id<Book>,
                pub name: Option<String>,
            }

            /// `Subscription` (`subscription.rb`): `belongs_to :subscriber`, `belongs_to :book`.
            #[model(table_name = "subscriptions")]
            #[belongs_to(subscriber: Subscriber)]
            #[belongs_to(book: Book)]
            pub struct Subscription {
                pub id: Id<Subscription>,
                pub subscriber_id: Option<String>,
                pub book_id: Option<Id<Book>>,
            }

            /// `Subscriber` (`subscriber.rb`), keyed on the string `nick`.
            #[model(table_name = "subscribers")]
            pub struct Subscriber {
                #[primary_key]
                pub nick: String,
                pub name: Option<String>,
            }
        }
    }
}

/// `developers` with Rails' `validates_inclusion_of :salary, in: 50000..200000`
/// (`models/developer.rb`), which `persistence_test` relies on for the failing bulk updates.
///
/// `validates_inclusion_of :salary, in: 50000..200000` as `#[validate(range(..))]`.
#[model(table_name = "developers")]
pub struct ValidDeveloper {
    pub id: Id<ValidDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    #[validate(range(min = 50_000, max = 200_000))]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
    /// `attribute :last_name` (the column itself is ignored).
    #[transient]
    pub last_name: Option<String>,
}
impl crate::ser::Ser for ValidDeveloper {
    fn ser(&self) -> serde_json::Value {
        // `attribute :last_name` is an attribute of the record Rails prints, after the columns.
        let mut value = crate::ser::record(self);
        if let Some(attrs) = value.get_mut("attributes").and_then(|a| a.as_object_mut()) {
            attrs.insert(
                "last_name".to_owned(),
                self.last_name
                    .clone()
                    .map_or(serde_json::Value::Null, serde_json::Value::String),
            );
        }
        value
    }
}

/// `topics` with the callbacks `persistence_test` hangs on `Topic`.
///
/// `validates_presence_of :title` (`Reply`), `before_update :change_approved_before_save`
/// (`important = "approve"` approves the row) and `before_update :throw_abort`
/// (`important = "abort"`).
///
/// The sentinel is a value in `important`, because a hook sees only the write.
#[model(table_name = "topics", callbacks)]
pub struct HookedTopic {
    pub id: Id<HookedTopic>,
    #[column(max_len = 250)]
    #[validate(presence)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub content: Option<String>,
    pub important: Option<String>,
    #[column(default)]
    pub approved: Option<bool>,
}
crate::ser_model!(HookedTopic);

impl Callbacks for HookedTopic {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        match changes.get(Self::important).as_deref() {
            Some("approve") => changes.set(Self::approved, true),
            Some("abort") => return Err(Error::aborted::<Self>(Op::Update)),
            _ => {}
        }
        Ok(())
    }
}

/// `UpdateAllTest::TopicWithCallbacks` (`relation/update_all_test.rb:30`), over `topics`:
/// `before_update` fills a blank `author_name` with "David"; `after_update` stores the table's
/// row count in [`UPDATE_CALLBACK_TOPIC_COUNT`] (Rails' `topic_count`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "topics", callbacks)]
pub struct UpdateCallbackTopic {
    pub id: Id<UpdateCallbackTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}
crate::ser_model!(UpdateCallbackTopic);

/// What `after_update` last counted, `-1` before any update.
pub static UPDATE_CALLBACK_TOPIC_COUNT: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);

impl Callbacks for UpdateCallbackTopic {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        if changes
            .get(Self::author_name)
            .is_none_or(|n| n.trim().is_empty())
        {
            changes.set(Self::author_name, "David".to_owned());
        }
        Ok(())
    }

    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if matches!(op, Op::Update) {
            let n = Self::query().count().on(db).await?;
            UPDATE_CALLBACK_TOPIC_COUNT.store(n, std::sync::atomic::Ordering::SeqCst);
        }
        Ok(())
    }
}

/// `topics` with `updated_at` managed, as Rails manages it: every write stamps it.
#[model(table_name = "topics")]
pub struct TouchTopic {
    pub id: Id<TouchTopic>,
    pub title: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(TouchTopic);

/// `developers` with `before_save :change_name` / `before_update :change_name`
/// (`timestamp_test`): an existing row's name becomes "Jack Bauer" on every write.
#[model(table_name = "developers", callbacks)]
pub struct MutatingDeveloper {
    pub id: Id<MutatingDeveloper>,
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
crate::ser_model!(MutatingDeveloper);

impl Callbacks for MutatingDeveloper {
    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        changes.set(Self::name, "Jack Bauer");
        Ok(())
    }
}

/// `Book` with `created_at`/`updated_at` managed (`insert_all_test`: Rails' `record_timestamps`
/// is on). `updated_on` is a date column Rails also stamps; loco-orm manages one pair only.
#[model(table_name = "books")]
pub struct ManagedBook {
    pub id: Id<ManagedBook, i32>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<Date>,
}
crate::ser_model!(ManagedBook);

/// `Ship` with `created_at`/`updated_at` managed; `created_on`/`updated_on` are plain.
#[model(table_name = "ships")]
pub struct ManagedShip {
    pub id: Id<ManagedShip>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(ManagedShip);

/// `WrongReply` (`models/reply.rb`): `validate :errors_on_empty_content`,
/// `validate :check_empty_title` and `validate :title_is_wrong_create`, over `topics`.
///
/// The `on: :create` / `on: :update` / `on: :special_case` variants need validation contexts
/// (deferred, `validation-contexts`); the rows ported here do not reach them.
#[model(table_name = "topics")]
pub struct WrongReply {
    pub id: Id<WrongReply>,
    #[validate(presence(message = "Empty"), custom = not_wrong_create)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    #[validate(presence(message = "Empty"))]
    pub content: Option<String>,
    pub parent_id: Option<i32>,
}
crate::ser_model!(WrongReply);

/// `title_is_wrong_create`.
fn not_wrong_create(title: &String) -> std::result::Result<(), String> {
    if title == "Wrong Create" {
        Err("is Wrong Create".to_owned())
    } else {
        Ok(())
    }
}

/// `Boy` (`models/boy.rb`) over `humans`, with `validates_absence_of :name`
/// (`absence_validation_test`) or `validates_presence_of :name` (`presence_validation_test`).
#[model(table_name = "humans")]
pub struct AbsentNameHuman {
    pub id: Id<AbsentNameHuman>,
    #[validate(absence)]
    pub name: Option<String>,
}
crate::ser_model!(AbsentNameHuman);

/// See [`AbsentNameHuman`].
#[model(table_name = "humans")]
pub struct PresentNameHuman {
    pub id: Id<PresentNameHuman>,
    #[validate(presence)]
    pub name: Option<String>,
}
crate::ser_model!(PresentNameHuman);

/// `MyClass` of `numericality_validation_test` (`test_on_abstract_class`): `numeric_data` with
/// `validates :bank_balance, numericality: { equal_to: 10_000_000.12 }`. The value is already a
/// typed decimal, so the rule is the bound (`range` with both ends equal).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "numeric_data")]
pub struct BalancedNumeric {
    pub id: Id<BalancedNumeric>,
    #[validate(range(min = balance(), max = balance()))]
    pub bank_balance: Option<Decimal>,
}
crate::ser_model!(BalancedNumeric);

fn balance() -> Decimal {
    Decimal::new(1_000_000_012, 2)
}

/// `Interest` with `validates_presence_of :human` (`association_validation_test`): the
/// `belongs_to` is present when its key is.
#[model(table_name = "interests")]
pub struct HumanInterest {
    pub id: Id<HumanInterest>,
    pub topic: Option<String>,
    #[validate(presence)]
    pub human_id: Option<i32>,
}
crate::ser_model!(HumanInterest);

/// Whether `DupTopic`'s `after_initialize` has run (`Topic.after_initialize_called`).
pub static DUP_TOPIC_INITIALIZED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// `Topic` with an `after_initialize` that sets a flag (`dup_test.rb` `test_dup_after_initialize_callbacks`, D743).
#[model(table_name = "topics", callbacks)]
pub struct DupTopic {
    pub id: Id<DupTopic>,
    pub title: Option<String>,
}

impl Callbacks for DupTopic {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_initialize(|_| {
            DUP_TOPIC_INITIALIZED.store(true, std::sync::atomic::Ordering::SeqCst);
        });
    }
}
