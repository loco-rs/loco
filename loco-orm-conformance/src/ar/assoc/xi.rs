//! Unit XI (D2807): models of the strict-loading audit rows (`strict_loading_test.rb`, formerly `na(R01)`).
//!
//! `developers` and `audit_logs` again, each declared the way a row needs it: a model that is strict by
//! default, a `has_many` that is `strict_loading`, and the two together.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;
use loco_orm::{Member, Owner};

/// `Developer` with `self.strict_loading_by_default = true`.
#[model(table_name = "developers", strict_loading_by_default)]
#[has_many(required_audit_logs: RequiredLog, foreign_key = developer_id)]
pub struct SbdDeveloper {
    pub id: Id<SbdDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(SbdDeveloper);

/// `AuditLog` of an [`AuditedDeveloper`].
#[model(table_name = "audit_logs")]
pub struct PlainLog {
    pub id: Id<PlainLog>,
    pub message: String,
    pub developer_id: Id<AuditedDeveloper>,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(PlainLog);

/// `AuditLog` with `self.strict_loading_by_default = true`.
#[model(table_name = "audit_logs", strict_loading_by_default)]
pub struct SbdLog {
    pub id: Id<SbdLog>,
    pub message: String,
    pub developer_id: Id<AuditedDeveloper>,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(SbdLog);

/// `Developer` with `audit_logs`, `strict_loading_audit_logs` (`has_many .., strict_loading: true`) and the
/// audit logs of a model that is strict by default.
#[model(table_name = "developers")]
#[has_many(audit_logs: PlainLog, foreign_key = developer_id)]
#[has_many(strict_loading_audit_logs: PlainLog, foreign_key = developer_id, strict_loading)]
#[has_many(sbd_audit_logs: SbdLog, foreign_key = developer_id)]
pub struct AuditedDeveloper {
    pub id: Id<AuditedDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(AuditedDeveloper);

/// `Developer` with `self.strict_loading_mode = :n_plus_one_only`.
#[model(
    table_name = "developers",
    strict_loading_by_default,
    strict_loading_mode = "n_plus_one_only"
)]
pub struct NpDeveloper {
    pub id: Id<NpDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(NpDeveloper);

/// `AuditLogRequired` (`belongs_to :developer, required: true`).
#[model(table_name = "audit_logs")]
#[belongs_to(developer: SbdDeveloper, required)]
pub struct RequiredLog {
    pub id: Id<RequiredLog>,
    pub message: String,
    pub developer_id: Id<SbdDeveloper>,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(RequiredLog);

/// `Developer` with `self.strict_loading_by_default = true` and
/// `belongs_to :strict_loading_off_mentor, strict_loading: false`.
#[model(table_name = "developers", strict_loading_by_default)]
#[belongs_to(strict_loading_off_mentor: crate::ar::assoc::l1::Mentor, foreign_key = mentor_id, strict_loading = false)]
pub struct MentoredDeveloper {
    pub id: Id<MentoredDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<Id<crate::ar::assoc::l1::Mentor>>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(MentoredDeveloper);

// ---- `accepts_nested_attributes_for` on deprecated associations (`nested_attributes_test.rb` `TestNestedAttributesDeprecated...`) --

/// `DATS::Car` with `accepts_nested_attributes_for :tires, :deprecated_tires, :bulb, :deprecated_bulb`.
#[model(table_name = "cars")]
#[has_many(tires: NTire, foreign_key = car_id, nested)]
#[has_many(deprecated_tires: NTire, foreign_key = car_id, deprecated, nested)]
#[has_one(bulb: NBulb, foreign_key = car_id, nested)]
#[has_one(deprecated_bulb: NBulb, foreign_key = car_id, deprecated, nested)]
pub struct NCar {
    pub id: Id<NCar>,
    pub person_id: Option<i64>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    pub bulbs_count: Option<i32>,
    pub custom_tires_count: Option<i32>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(NCar);

/// `DATS::Tire`.
#[model(table_name = "tires", params)]
pub struct NTire {
    pub id: Id<NTire>,
    pub car_id: Option<Id<NCar>>,
}
crate::ser_model!(NTire);

/// `DATS::Bulb`.
#[model(table_name = "bulbs", params)]
pub struct NBulb {
    #[column(name = "ID")]
    pub id: Id<NBulb>,
    pub car_id: Option<Id<NCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(NBulb);

// ---- `strict_loading!(mode: :n_plus_one_only)` over a collection (`strict_loading_test.rb:99`) ---------------------

/// `Project` with the `firm` it belongs to.
#[model(table_name = "projects")]
#[belongs_to(firm: crate::ar::assoc::Company, foreign_key = firm_id)]
pub struct FirmProject {
    pub id: Id<FirmProject>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<crate::ar::assoc::Company>>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(FirmProject);

/// `Developer` with `projects` (`has_and_belongs_to_many`).
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: FirmProject, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
pub struct ProjectDeveloper {
    pub id: Id<ProjectDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i64>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(ProjectDeveloper);

// ---- an unsaved object graph with `strict_loading!` on each object (`strict_loading_test.rb:331`) ---------------

/// `Firm`: `has_one :lead_developer, class_name: "Developer"`.
#[model(table_name = "companies", strict_loading_by_default)]
#[has_one(lead_developer: GDeveloper, foreign_key = firm_id)]
pub struct GFirm {
    pub id: Id<GFirm>,
    pub name: Option<String>,
}
crate::ser_model!(GFirm);

/// `Developer` with the `computer` whose `developer` column holds its key.
#[model(table_name = "developers")]
#[has_one(computer: GComputer, foreign_key = developer)]
#[belongs_to(firm: GFirm, foreign_key = firm_id)]
pub struct GDeveloper {
    pub id: Id<GDeveloper>,
    pub name: Option<String>,
    pub firm_id: Option<Id<GFirm>>,
}
crate::ser_model!(GDeveloper);

/// `Computer`: `belongs_to :developer, foreign_key: "developer"`, `has_one :firm, through: :developer`.
#[model(table_name = "computers", strict_loading_by_default)]
#[belongs_to(owned_by: GDeveloper, foreign_key = developer)]
#[has_one(firm: GFirm, through = owned_by, source = firm)]
pub struct GComputer {
    pub id: Id<GComputer>,
    pub system: Option<String>,
    pub developer: Id<GDeveloper>,
    #[column(name = "extendedWarranty")]
    pub extended_warranty: i64,
    pub timezone: Option<i64>,
    #[timestamp(created)]
    pub created_at: Timestamp,
    #[timestamp(updated)]
    pub updated_at: Timestamp,
}
crate::ser_model!(GComputer);

// ---- a has_many through a join table with no primary key (`has_many_through_associations_test.rb` `make_no_pk_hm_t`) -------

/// `Lesson`: `has_many :lesson_students`, `has_many :students, through: :lesson_students`.
#[model(table_name = "lessons")]
#[has_many(lesson_students: LessonStudent, foreign_key = lesson_id)]
#[has_many(students: XStudent, through = lesson_students, source = student)]
pub struct XLesson {
    pub id: Id<XLesson>,
    pub name: Option<String>,
}
crate::ser_model!(XLesson);

/// `Student`.
#[model(table_name = "students")]
pub struct XStudent {
    pub id: Id<XStudent>,
    pub name: Option<String>,
}
crate::ser_model!(XStudent);

/// `LessonStudent`: `lessons_students`, no primary key.
#[model(table_name = "lessons_students", primary_key = none, join_hooks)]
#[belongs_to(lesson: XLesson, foreign_key = lesson_id)]
#[belongs_to(student: XStudent, foreign_key = student_id)]
pub struct LessonStudent {
    pub lesson_id: Option<Id<XLesson>>,
    pub student_id: Option<Id<XStudent>>,
}

/// How many `LessonStudent` rows had `after_destroy` run in this process.
pub static LESSON_STUDENT_DESTROYED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

impl loco_orm::JoinHooks for LessonStudent {
    fn after_destroy(&self) -> Result<()> {
        LESSON_STUDENT_DESTROYED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

// ---- a through whose join record is invalid (`has_many_through_associations_test.rb:1261`) ------------------------

/// `Category`: `has_many :categorizations`, `has_many :authors, through: :categorizations`.
#[model(table_name = "categories")]
#[has_many(categorizations: XCzn, foreign_key = category_id)]
#[has_many(authors: XCznAuthor, through = categorizations, source = author)]
pub struct XCat {
    pub id: Id<XCat>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XCat);

/// `Categorization` with `validate { |r| r.errors.add(:base, "Invalid Categorization") }`: here `special` must be present and
/// the join row a through writes does not set it, so the join record never passes.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "categorizations")]
#[belongs_to(author: XCznAuthor)]
pub struct XCzn {
    pub id: Id<XCzn>,
    pub category_id: Option<Id<XCat>>,
    pub author_id: Option<Id<XCznAuthor>>,
    #[validate(presence)]
    pub special: Option<bool>,
}
crate::ser_model!(XCzn);

/// `Author`.
#[model(table_name = "authors")]
pub struct XCznAuthor {
    pub id: Id<XCznAuthor>,
    pub name: String,
}
crate::ser_model!(XCznAuthor);

// ---- `book.subscribers.new` (`inverse_associations_test.rb:203`, the plural inverse Rails finds by itself) ------------

/// `Book`: `has_many :subscriptions`, `has_many :subscribers, through: :subscriptions`.
#[model(table_name = "books")]
#[has_many(subscriptions: XSubscription, foreign_key = book_id, inverse_of = book)]
#[has_many(subscribers: XSubscriber, through = subscriptions, source = subscriber)]
pub struct XBook {
    pub id: Id<XBook>,
    pub name: Option<String>,
}
crate::ser_model!(XBook);

/// `Subscription`: `belongs_to :book` (the inverse of `Book#subscriptions`, declared), `belongs_to :subscriber`.
#[model(table_name = "subscriptions")]
#[belongs_to(book: XBook, inverse_of = subscriptions)]
#[belongs_to(subscriber: XSubscriber, counter_cache = books_count)]
pub struct XSubscription {
    pub id: Id<XSubscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<XBook>>,
}
crate::ser_model!(XSubscription);

/// `Subscriber`, keyed on `nick`.
#[model(table_name = "subscribers")]
#[has_many(subscriptions: XSubscription, foreign_key = subscriber_id)]
pub struct XSubscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    #[column(default)]
    pub books_count: i32,
}
impl crate::ser::Ser for XSubscriber {
    fn ser(&self) -> serde_json::Value {
        // Rails' `Subscriber` is keyed on `nick`: its `id` attribute is read as nil.
        let mut v = crate::ser::record(self);
        v["attributes"]["id"] = serde_json::Value::Null;
        v["attributes"]["update_count"] = serde_json::json!(0);
        v
    }
}

// ---- association callbacks and the inverse (`inverse_associations_test.rb:812`) -------------------------------------------

/// How many times `Human#add_called` ran in this process (`after_add: :add_called`).
pub static ADD_CALLED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn add_called(_: Owner<'_, CbHuman>, _: Member<'_, CbInterest>) -> Result<()> {
    ADD_CALLED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// `Human`: `has_many :interests_with_callbacks, after_add: :add_called, inverse_of: :human_with_callbacks`.
#[model(table_name = "humans")]
#[has_many(interests_with_callbacks: CbInterest, foreign_key = human_id, inverse_of = human_with_callbacks, after_add = add_called)]
pub struct CbHuman {
    pub id: Id<CbHuman>,
    pub name: Option<String>,
}
crate::ser_model!(CbHuman);

/// `Interest`: `belongs_to :human_with_callbacks, class_name: "Human", foreign_key: :human_id, inverse_of: :interests_with_callbacks`.
#[model(table_name = "interests")]
#[belongs_to(human_with_callbacks: CbHuman, foreign_key = human_id, inverse_of = interests_with_callbacks)]
pub struct CbInterest {
    pub id: Id<CbInterest>,
    pub topic: Option<String>,
    pub human_id: Option<Id<CbHuman>>,
}
crate::ser_model!(CbInterest);

/// `Comment` of the self-referential rows: `belongs_to :parent`, `has_many :children`.
#[model(table_name = "comments")]
#[belongs_to(parent: SelfComment, foreign_key = parent_id, inverse_of = children)]
#[has_many(children: SelfComment, foreign_key = parent_id, inverse_of = parent)]
pub struct SelfComment {
    pub id: Id<SelfComment>,
    pub post_id: i64,
    pub body: String,
    pub parent_id: Option<Id<SelfComment>>,
}
crate::ser_model!(SelfComment);

// ---- the polymorphic interests (`inverse_associations_test.rb:1004`, `:1032`) ----------------------------------------

/// `Human`: `has_many :polymorphic_interests, class_name: "Interest", as: :polymorphic_human`.
#[model(table_name = "humans")]
#[has_many(polymorphic_interests: PInterest, as = polymorphic_human)]
pub struct PHuman {
    pub id: Id<PHuman>,
    pub name: Option<String>,
}
crate::ser_model!(PHuman);

/// `Interest`: `belongs_to :polymorphic_human, polymorphic: true, inverse_of: :polymorphic_interests`.
#[model(table_name = "interests")]
pub struct PInterest {
    pub id: Id<PInterest>,
    pub topic: Option<String>,
    #[polymorphic(PHuman = "Human")]
    pub polymorphic_human: Option<PInterestHuman>,
}
crate::ser_model!(PInterest);

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
fn p_add_called(_: Owner<'_, CbPHuman>, _: Member<'_, CbPInterest>) -> Result<()> {
    ADD_CALLED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    Ok(())
}

/// `Human`: `has_many :polymorphic_interests_with_callbacks, as: :polymorphic_human, before_add/after_add: :add_called`.
#[model(table_name = "humans")]
#[has_many(polymorphic_interests_with_callbacks: CbPInterest, as = polymorphic_human, after_add = p_add_called)]
pub struct CbPHuman {
    pub id: Id<CbPHuman>,
    pub name: Option<String>,
}
crate::ser_model!(CbPHuman);

/// `Interest`: `belongs_to :polymorphic_human_with_callbacks, polymorphic: true, inverse_of: :polymorphic_interests_with_callbacks`.
#[model(table_name = "interests")]
pub struct CbPInterest {
    pub id: Id<CbPInterest>,
    pub topic: Option<String>,
    #[polymorphic(CbPHuman = "Human")]
    pub polymorphic_human: Option<CbPInterestHuman>,
}
crate::ser_model!(CbPInterest);

// ---- inverse_associations_test (D2809) -------------------------------------------------------

/// `Branch`: `has_many :branches`, `belongs_to :branch, optional: true`, each naming the other as its inverse.
#[model(table_name = "branches")]
#[has_many(branches: XiBranch, foreign_key = branch_id, inverse_of = branch)]
#[belongs_to(branch: XiBranch, inverse_of = branches)]
pub struct XiBranch {
    pub id: Id<XiBranch>,
    pub branch_id: Option<Id<XiBranch>>,
}
crate::ser_model!(XiBranch);

/// `Cpk::Order` with `has_one :book`, whose `belongs_to :order` is its inverse.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
#[has_one(book: XiBook, foreign_key = (shop_id, order_id), inverse_of = order)]
pub struct XiOrder {
    pub shop_id: i32,
    #[column(default)]
    pub id: i64,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(XiOrder);

/// `Cpk::Book`: `belongs_to :order, foreign_key: [:shop_id, :order_id], autosave: true`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(order: XiOrder, foreign_key = (shop_id, order_id), autosave, inverse_of = book)]
pub struct XiBook {
    pub author_id: Id<XiAuthor>,
    pub id: i32,
    pub title: Option<String>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(XiBook);

/// `Cpk::Author`: `has_many :books`.
#[model(table_name = "cpk_authors")]
#[has_many(books: XiBook, foreign_key = author_id)]
pub struct XiAuthor {
    pub id: Id<XiAuthor>,
    pub name: Option<String>,
}
crate::ser_model!(XiAuthor);

// ---- eager_load_includes_full_sti_class_test (D2809) ------------------------------------------

/// `Namespaced::Post` with `store_full_class_name = true`: a polymorphic reference to it stores `Namespaced::Post`.
#[model(table_name = "posts")]
#[has_one(tagging: XiNsTagging, as = taggable)]
pub struct XiNsPostFull {
    pub id: Id<XiNsPostFull>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(XiNsPostFull);

/// `Namespaced::Post` with `store_full_class_name = false`: it stores the demodulized `Post`.
#[model(table_name = "posts")]
#[has_one(tagging: XiNsTagging, as = taggable)]
pub struct XiNsPostShort {
    pub id: Id<XiNsPostShort>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(XiNsPostShort);

/// `Tagging`: `belongs_to :taggable, polymorphic: true`; the two spellings of the namespaced post.
#[model(table_name = "taggings")]
pub struct XiNsTagging {
    pub id: Id<XiNsTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(XiNsPostFull = "Namespaced::Post", XiNsPostShort = "Post")]
    pub taggable: XiNsTaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XiNsTagging);

// ---- has_one_associations_test (D2810) -----------------------------------------------------------

/// `Pirate`: `has_one :ship`.
#[model(table_name = "pirates")]
#[has_one(ship: XiShip, foreign_key = pirate_id)]
pub struct XiPirate {
    pub id: Id<XiPirate>,
    pub catchphrase: Option<String>,
}
crate::ser_model!(XiPirate);

/// `Ship`: `validates_presence_of :name`, every column of `ships`.
#[model(table_name = "ships")]
#[belongs_to(pirate: XiPirate, foreign_key = pirate_id)]
pub struct XiShip {
    pub id: Id<XiShip>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<XiPirate>>,
    pub developer_id: Option<i64>,
    pub update_only_pirate_id: Option<i64>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(XiShip);

// ---- has_one_through_associations_test 432: a default scope that reads the current customer -------

thread_local! {
    static CURRENT_CUSTOMER: std::cell::Cell<Option<i64>> = const { std::cell::Cell::new(None) };
}

/// `CustomerCarrier.current_customer = customer` (a `cattr_accessor`, so thread-local state).
pub fn set_current_customer(customer: Option<i64>) {
    CURRENT_CUSTOMER.with(|current| current.set(customer));
}

/// `Carrier`.
#[model(table_name = "carriers")]
pub struct XiCarrier {
    pub id: Id<XiCarrier>,
}
crate::ser_model!(XiCarrier);

/// `Customer`.
#[model(table_name = "customers")]
pub struct XiCustomer {
    pub id: Id<XiCustomer>,
}
crate::ser_model!(XiCustomer);

/// `CustomerCarrier`: `default_scope -> { current_customer ? where(customer: current_customer) : all }`.
#[model(table_name = "customer_carriers", default_scope = customer_scope)]
#[belongs_to(carrier: XiCarrier)]
pub struct XiCustomerCarrier {
    pub id: Id<XiCustomerCarrier>,
    pub customer_id: Option<i64>,
    pub carrier_id: Option<Id<XiCarrier>>,
}
crate::ser_model!(XiCustomerCarrier);

fn customer_scope(q: Query<XiCustomerCarrier>) -> Query<XiCustomerCarrier> {
    match CURRENT_CUSTOMER.with(std::cell::Cell::get) {
        Some(customer) => q.filter(XiCustomerCarrier::customer_id.eq(customer)),
        None => q,
    }
}

/// `ShopAccount`: `has_one :carrier, through: :customer_carrier`.
#[model(table_name = "shop_accounts")]
#[belongs_to(customer_carrier: XiCustomerCarrier)]
#[has_one(carrier: XiCarrier, through = customer_carrier, source = carrier)]
pub struct XiShopAccount {
    pub id: Id<XiShopAccount>,
    pub customer_id: Option<i64>,
    pub customer_carrier_id: Option<Id<XiCustomerCarrier>>,
}
crate::ser_model!(XiShopAccount);

// ---- has_one_through_associations_test 96: the through record is built with the target -------------

/// `Member`: `belongs_to :member_type`, `belongs_to :admittable, polymorphic: true`.
#[model(table_name = "members")]
#[belongs_to(member_type: XiMemberType)]
pub struct XiMember {
    pub id: Id<XiMember>,
    pub name: Option<String>,
    #[polymorphic(XiMember = "Member")]
    pub admittable: Option<XiMemberAdmittable>,
    pub member_type_id: Option<Id<XiMemberType>>,
}
crate::ser_model!(XiMember);

/// `MemberType`.
#[model(table_name = "member_types")]
pub struct XiMemberType {
    pub id: Id<XiMemberType>,
    pub name: Option<String>,
}
crate::ser_model!(XiMemberType);

/// `MemberDetail`: `belongs_to :member`, `has_one :member_type, through: :member` and
/// `has_one :admittable, through: :member, source_type: "Member"`.
#[model(table_name = "member_details")]
#[belongs_to(member: XiMember)]
#[has_one(member_type: XiMemberType, through = member, source = member_type)]
#[has_one(admittable: XiMember, through = member, source = admittable, source_type = XiMember)]
pub struct XiMemberDetail {
    pub id: Id<XiMemberDetail>,
    pub member_id: Option<Id<XiMember>>,
    pub extra_data: Option<String>,
}
crate::ser_model!(XiMemberDetail);

// ---- belongs_to_associations_test 235 and 1471 ---------------------------------------------------

thread_local! {
    static SCOPE_COUNTER: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}

/// The number of times the default scope of [`XiCntPost`] was evaluated (the test's `counter`).
pub fn scope_counter() -> i64 {
    SCOPE_COUNTER.with(std::cell::Cell::get)
}

/// Reset the counter (a new test's `counter = 0`).
pub fn reset_scope_counter() {
    SCOPE_COUNTER.with(|c| c.set(0));
}

/// `posts` with `default_scope -> { counter += 1; where("id = :inc", inc: counter) }`.
#[model(table_name = "posts", default_scope = counted_post)]
pub struct XiCntPost {
    pub id: Id<XiCntPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(XiCntPost);

fn counted_post(q: Query<XiCntPost>) -> Query<XiCntPost> {
    let n = SCOPE_COUNTER.with(|c| {
        c.set(c.get() + 1);
        c.get()
    });
    q.filter(XiCntPost::id.eq(Id::<XiCntPost>::new(n)))
}

/// `comments`: `belongs_to :post, inverse_of: false`.
#[model(table_name = "comments")]
#[belongs_to(post: XiCntPost)]
pub struct XiCntComment {
    pub id: Id<XiCntComment>,
    pub post_id: Id<XiCntPost>,
    pub body: String,
}
crate::ser_model!(XiCntComment);

/// `records`: the row `Attachment#record` points at, as a `Blob` (`polymorphic_name`).
#[model(table_name = "records")]
pub struct XiBlob {
    pub id: Id<XiBlob>,
}
crate::ser_model!(XiBlob);

/// `records` as a `Document`.
#[model(table_name = "records")]
pub struct XiDocument {
    pub id: Id<XiDocument>,
}
crate::ser_model!(XiDocument);

/// `Attachment`: `belongs_to :record, polymorphic: true`, over a `Blob` or a `Document`.
#[model(table_name = "attachments")]
pub struct XiAttachment {
    pub id: Id<XiAttachment>,
    #[polymorphic(XiBlob = "Blob", XiDocument = "Document")]
    pub record: XiAttachmentRecord,
}
crate::ser_model!(XiAttachment);

// ---- inverse_associations_test 706: changing the key drops the inversed target (D2813) -----------------

/// `Post` with every column of `posts`: `has_many :comments` (the inverse of `Comment#post`).
#[model(table_name = "posts")]
#[has_many(comments: XiStalePostComment, foreign_key = post_id, inverse_of = post)]
pub struct XiStalePost {
    pub id: Id<XiStalePost>,
    pub author_id: Option<i64>,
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
crate::ser_model!(XiStalePost);

/// `Comment`: `belongs_to :post, counter_cache: :legacy_comments_count`, the inverse of `Post#comments`.
#[model(table_name = "comments")]
#[belongs_to(post: XiStalePost, counter_cache = legacy_comments_count, inverse_of = comments)]
pub struct XiStalePostComment {
    pub id: Id<XiStalePostComment>,
    pub post_id: Id<XiStalePost>,
    pub body: String,
}
crate::ser_model!(XiStalePostComment);

// ---- inverse_associations_test 971/983/993: the inversed human after a save (D2813) --------------------

/// `Human`: `has_one :face, inverse_of: :human`. `add_callback_called` is a Ruby attribute, false here.
#[model(table_name = "humans")]
#[has_one(face: XiStaleFace, foreign_key = human_id, inverse_of = human)]
pub struct XiStaleHuman {
    pub id: Id<XiStaleHuman>,
    pub name: Option<String>,
}
impl crate::ser::Ser for XiStaleHuman {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["add_callback_called"] = serde_json::json!(false);
        v
    }
}

/// `Face`: `belongs_to :human, inverse_of: :face`.
#[model(table_name = "faces")]
#[belongs_to(human: XiStaleHuman, inverse_of = face)]
pub struct XiStaleFace {
    pub id: Id<XiStaleFace>,
    pub description: Option<String>,
    pub human_id: Option<Id<XiStaleHuman>>,
}
crate::ser_model!(XiStaleFace);

/// `Human`: `has_one :autosave_face, class_name: "Face", autosave: true, foreign_key: :human_id,
/// inverse_of: :autosave_human`.
#[model(table_name = "humans")]
#[has_one(autosave_face: XiAhFace, foreign_key = human_id, autosave, inverse_of = autosave_human)]
pub struct XiAhHuman {
    pub id: Id<XiAhHuman>,
    pub name: Option<String>,
}
impl crate::ser::Ser for XiAhHuman {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["add_callback_called"] = serde_json::json!(false);
        v
    }
}

/// `Face`: `belongs_to :autosave_human, class_name: "Human", foreign_key: :human_id, inverse_of: :autosave_face`.
#[model(table_name = "faces")]
#[belongs_to(autosave_human: XiAhHuman, foreign_key = human_id, inverse_of = autosave_face)]
pub struct XiAhFace {
    pub id: Id<XiAhFace>,
    pub description: Option<String>,
    pub human_id: Option<Id<XiAhHuman>>,
}
crate::ser_model!(XiAhFace);

// ---- inheritance_test 161/180: abstract classes and the base of a family (D2813) ----------------------

/// `LoosePerson`: `self.abstract_class = true` over `people`.
pub struct LoosePerson;

impl loco_orm::model::AbstractModel for LoosePerson {
    const NAME: &'static str = "LoosePerson";
}

/// `LooseDescendant < LoosePerson`: the first concrete class under an abstract one is a base.
#[model(table_name = "people")]
pub struct LooseDescendant {
    pub id: Id<LooseDescendant>,
    pub first_name: String,
}
crate::ser_model!(LooseDescendant);

/// The class names `TightPerson`'s inheritance column would hold.
#[db_enum]
pub enum WhichTightPerson {
    #[stored("TightPerson")]
    TightPerson,
    #[stored("TightDescendant")]
    TightDescendant,
}

/// `TightPerson`: a concrete class over `people`, the base of its family. The rows only reflect on the
/// classes (nothing reads the table, which has no `type` column).
#[model(table_name = "people", sti(column = type_))]
pub struct TightPerson {
    pub id: Id<TightPerson>,
    pub first_name: String,
    #[column(name = "type")]
    pub type_: Option<WhichTightPerson>,
}
crate::ser_model!(TightPerson);

/// `TightDescendant < TightPerson`.
#[model(
    table_name = "people",
    sti(column = type_, kinds = [WhichTightPerson::TightDescendant], within = [TightPerson])
)]
pub struct TightDescendant {
    pub id: Id<TightDescendant>,
    pub first_name: String,
    #[column(name = "type")]
    pub type_: WhichTightPerson,
}
crate::ser_model!(TightDescendant);

// ---- associations_test 146 and has_many_associations_test 894/905/917 (D2814) --------------------

/// `Firm`: `has_many :clients, -> { order "id" }`, `has_many :association_with_references, -> { references(:foo) }`.
#[model(table_name = "companies")]
#[has_many(clients: XiFirmClient, foreign_key = firm_id, scope = |q| q.filter(XiFirmClient::type_.eq("Client")).order(XiFirmClient::id.asc()))]
#[has_many(rel_foo: XiFoo, foreign_key = firm_id)]
#[has_many(association_with_references: XiFirmClient, foreign_key = firm_id, scope = |q| q.references(XiClientsFirm::rel_foo))]
pub struct XiClientsFirm {
    pub id: Id<XiClientsFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(XiClientsFirm);

/// `Client` of an [`XiClientsFirm`].
#[model(table_name = "companies")]
pub struct XiFirmClient {
    pub id: Id<XiFirmClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<XiClientsFirm>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<crate::int_enums::CompanyStatus>,
}
/// The Rails `Client` record carries a `metadata` attribute no column backs (`nil` here).
impl crate::ser::Ser for XiFirmClient {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["metadata"] = serde_json::Value::Null;
        v
    }
}

/// The table `foo` a scope names with `references(:foo)`; nothing reads it.
#[model(table_name = "foo")]
pub struct XiFoo {
    pub id: Id<XiFoo>,
    pub firm_id: Option<Id<XiClientsFirm>>,
}
crate::ser_model!(XiFoo);

// ---- associations_test 751-788: `OverridingAssociationsTest` (D2814) -----------------------------

#[allow(
    clippy::unnecessary_wraps,
    reason = "the Result/Option return is the callback shape this fn is registered as, and pub signatures are frozen for the tests"
)]
const fn enlist(_: Owner<'_, XiPeopleList>, _: Member<'_, XiPerson>) -> Result<()> {
    Ok(())
}

/// `PeopleList`: `has_and_belongs_to_many :has_and_belongs_to_many, before_add: :enlist`,
/// `has_many :has_many, before_add: :enlist`, `belongs_to :belongs_to`, `has_one :has_one`.
#[model(table_name = "people_lists")]
#[has_and_belongs_to_many(has_and_belongs_to_many: XiPerson, join_table = "people_lists_people", foreign_key = "people_list_id", association_foreign_key = "person_id", before_add = enlist)]
#[has_many(has_many: XiPerson, foreign_key = people_list_id, before_add = enlist)]
#[belongs_to(belongs_to: XiPerson, foreign_key = belongs_to_id)]
#[has_one(has_one: XiPerson, foreign_key = people_list_id)]
pub struct XiPeopleList {
    pub id: Id<XiPeopleList>,
    pub belongs_to_id: Option<Id<XiPerson>>,
}
crate::ser_model!(XiPeopleList);

/// The `Person` a [`XiPeopleList`] reaches.
#[model(table_name = "people")]
pub struct XiPerson {
    pub id: Id<XiPerson>,
    pub people_list_id: Option<Id<XiPeopleList>>,
}
crate::ser_model!(XiPerson);

/// `DifferentPeopleList < PeopleList`: the four associations declared again with `class_name: "DifferentPerson"`
/// and no callbacks.
#[model(table_name = "people_lists")]
#[has_and_belongs_to_many(has_and_belongs_to_many: XiDifferentPerson, join_table = "people_lists_people", foreign_key = "people_list_id", association_foreign_key = "person_id")]
#[has_many(has_many: XiDifferentPerson, foreign_key = people_list_id)]
#[belongs_to(belongs_to: XiDifferentPerson, foreign_key = belongs_to_id)]
#[has_one(has_one: XiDifferentPerson, foreign_key = people_list_id)]
pub struct XiDifferentPeopleList {
    pub id: Id<XiDifferentPeopleList>,
    pub belongs_to_id: Option<Id<XiDifferentPerson>>,
}
crate::ser_model!(XiDifferentPeopleList);

/// `DifferentPerson`.
#[model(table_name = "different_people")]
pub struct XiDifferentPerson {
    pub id: Id<XiDifferentPerson>,
    pub people_list_id: Option<Id<XiDifferentPeopleList>>,
}
crate::ser_model!(XiDifferentPerson);

// ---- has_many_associations_test 155: a default scope on the target is not cached (D2814) ---------

/// How many times the default scope of [`XiCountedComment`] ran (the test's `counter`).
pub static COMMENT_SCOPE_CALLS: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn counted_comment(q: Query<XiCountedComment>) -> Query<XiCountedComment> {
    let n = COMMENT_SCOPE_CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    q.filter(XiCountedComment::id.eq(Id::<XiCountedComment>::new(n)))
}

/// `comments` with `default_scope -> { counter += 1; where("id = :inc", inc: counter) }`.
#[model(table_name = "comments", default_scope = counted_comment)]
pub struct XiCountedComment {
    pub id: Id<XiCountedComment>,
    pub post_id: Id<XiCountedPost>,
    pub body: String,
}
crate::ser_model!(XiCountedComment);

/// `posts`: `has_many :comments` over [`XiCountedComment`].
#[model(table_name = "posts")]
#[has_many(comments: XiCountedComment, foreign_key = post_id)]
pub struct XiCountedPost {
    pub id: Id<XiCountedPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(XiCountedPost);

// ---- has_many_associations_test 307 and 2662: a build sets the inverse (D2814) -------------------

/// `Car`: `has_many :bulbs` (its inverse is `Bulb#car`).
#[model(table_name = "cars")]
#[has_many(bulbs: XiCarBulb, foreign_key = car_id, inverse_of = car)]
pub struct XiBulbCar {
    pub id: Id<XiBulbCar>,
    pub person_id: Option<i64>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    pub bulbs_count: Option<i32>,
    pub custom_tires_count: Option<i32>,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(XiBulbCar);

/// `Bulb`: `belongs_to :car`.
#[model(table_name = "bulbs")]
#[belongs_to(car: XiBulbCar, inverse_of = bulbs)]
pub struct XiCarBulb {
    #[column(name = "ID")]
    pub id: Id<XiCarBulb>,
    pub car_id: Option<Id<XiBulbCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(XiCarBulb);

/// `Post`: `has_many :taggings, as: :taggable`.
#[model(table_name = "posts")]
#[has_many(taggings: XiInvTagging, as = taggable)]
pub struct XiInvPost {
    pub id: Id<XiInvPost>,
    pub author_id: Option<i64>,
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
crate::ser_model!(XiInvPost);

/// `Tagging`: `belongs_to :taggable, polymorphic: true`.
#[model(table_name = "taggings")]
pub struct XiInvTagging {
    pub id: Id<XiInvTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(XiInvPost = "Post")]
    pub taggable: XiInvTaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XiInvTagging);
