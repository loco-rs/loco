//! Unit RR (D219): models of the record-level persistence ports (`has_secure_token`,
//! `normalizes`, `touch`, `touch_later`, `readonly`, `alias_attribute`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `users` with `has_secure_token` and `has_secure_token :auth_token, length: 36`.
#[model(table_name = "users")]
pub struct RrUser {
    pub id: Id<RrUser>,
    #[column(secure_token)]
    pub token: Option<String>,
    #[column(secure_token(length = 36))]
    pub auth_token: Option<String>,
}
crate::ser_model!(RrUser);

/// `Class.new(ActiveRecord::Base) { self.table_name = "users"; has_secure_token on: :initialize }`.
#[model(table_name = "users")]
pub struct RrInitUser {
    pub id: Id<RrInitUser>,
    #[column(secure_token(initialize))]
    pub token: Option<String>,
}
crate::ser_model!(RrInitUser);

/// `normalizes :name, with: -> name { name.presence&.titlecase }`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "pub signature is frozen; the tests call it with an owned value"
)]
fn titlecase(name: String) -> Option<String> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    Some(
        name.split(' ')
            .map(|word| {
                let mut chars = word.chars();
                chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
                })
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// `normalizes :manufactured_at, with: -> time { time.noon }`.
const fn noon(time: NaiveDateTime) -> Option<NaiveDateTime> {
    time.date().and_hms_opt(12, 0, 0)
}

/// `NormalizedAircraft < Aircraft`.
#[model(table_name = "aircraft")]
pub struct RrNormalizedAircraft {
    pub id: Id<RrNormalizedAircraft>,
    #[column(normalize = titlecase)]
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
    pub wheels_owned_at: Option<NaiveDateTime>,
    #[column(default, normalize = noon)]
    pub manufactured_at: Option<NaiveDateTime>,
}
crate::ser_model!(RrNormalizedAircraft);

/// `Developer.record_timestamps = false`: the `legacy_updated_*` stamps are not written on save.
#[model(table_name = "developers", record_timestamps = false)]
pub struct RrUnstampedDeveloper {
    pub id: Id<RrUnstampedDeveloper>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(RrUnstampedDeveloper);

/// `Owner` with `updated_at` managed.
#[model(table_name = "owners")]
pub struct RrHappyOwner {
    #[primary_key]
    pub owner_id: Id<RrHappyOwner>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
}
crate::ser_model!(RrHappyOwner);

/// `Pet`: `belongs_to :owner, touch: :happy_at`.
#[model(table_name = "pets")]
#[belongs_to(owner: RrHappyOwner, foreign_key = owner_id, touch = happy_at)]
pub struct RrHappyPet {
    #[primary_key]
    pub pet_id: Id<RrHappyPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<RrHappyOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(RrHappyPet);

/// `Topic` with both stamps managed.
#[model(table_name = "topics")]
pub struct RrTopic {
    pub id: Id<RrTopic>,
    pub title: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(RrTopic);

/// `Invoice` with `updated_at` managed.
#[model(table_name = "invoices")]
pub struct RrInvoice {
    pub id: Id<RrInvoice>,
    pub balance: Option<i32>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(RrInvoice);

/// Rails' `readonly?` on a row: a row a `readonly` query returned is, a plain one is not. The
/// answer is the row's type; the models that can be read through a `readonly` query are listed.
pub trait ReadonlyP {
    fn readonly_p(&self) -> bool;
}

impl<T> ReadonlyP for loco_orm::Readonly<T> {
    fn readonly_p(&self) -> bool {
        true
    }
}

macro_rules! plain_rows {
    ($($t:ty),+ $(,)?) => {$(
        impl ReadonlyP for $t {
            fn readonly_p(&self) -> bool {
                false
            }
        }
    )+};
}
plain_rows!(
    crate::schema::d::Developer,
    crate::ar::ij::Comment,
    crate::ar::ij::Author,
    crate::ar::ht::HtPerson,
    crate::schema::c::Comment,
    crate::ar::assoc::t1::hmt::Person,
    crate::ar::assoc::Account,
    crate::ar::assoc::h1::Developer,
    crate::ar::assoc::f1::Post
);

/// `ReadonlyNameShip`: `attr_readonly :name`.
#[model(table_name = "ships")]
pub struct RrReadonlyNameShip {
    pub id: Id<RrReadonlyNameShip>,
    #[column(readonly)]
    pub name: Option<String>,
}
crate::ser_model!(RrReadonlyNameShip);

// ---- readonly relations (`-> { readonly }`, D219) ---------------------------------------------

// D268: the `Ser` impl for a loco_orm type moved to `src/ser_foreign.rs` (orphan rule: only the core crate may write it).
use crate::ar::assoc::t2::WhichCompany;

/// `Firm`: `has_one :readonly_account, -> { readonly }` and `has_many :accounts`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichCompany::Firm]))]
#[has_one(readonly_account: crate::ar::assoc::Account, foreign_key = firm_id, readonly)]
#[has_one(account: crate::ar::assoc::Account, foreign_key = firm_id)]
#[has_many(accounts: crate::ar::assoc::Account, foreign_key = firm_id)]
pub struct RrFirm {
    pub id: Id<RrFirm>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
}
impl crate::ser::Ser for RrFirm {
    fn ser(&self) -> serde_json::Value {
        // `Firm` declares a `metadata` attribute over no column (`company.rb`).
        let mut v = crate::ser::record(self);
        v["attributes"]["metadata"] = serde_json::Value::Null;
        v
    }
}

/// `Client`: `belongs_to :readonly_firm, -> { readonly }, class_name: "Firm", foreign_key: "firm_id"`.
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [WhichCompany::Client, WhichCompany::VerySpecialClient])
)]
#[belongs_to(readonly_firm: RrFirm, foreign_key = firm_id, readonly)]
pub struct RrClient {
    pub id: Id<RrClient>,
    #[column(name = "type")]
    pub type_: WhichCompany,
    pub firm_id: Option<Id<RrFirm>>,
}

/// `Project`: `has_and_belongs_to_many :readonly_developers, -> { readonly }, class_name: "Developer"`.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(
    readonly_developers: crate::ar::assoc::h1::Developer,
    join_table = "developers_projects",
    foreign_key = "project_id",
    readonly
)]
#[has_and_belongs_to_many(
    developers: crate::ar::assoc::h1::Developer,
    join_table = "developers_projects",
    foreign_key = "project_id"
)]
pub struct RrProject {
    pub id: Id<RrProject>,
    pub name: Option<String>,
}

/// `Author`: `has_many :readonly_comments, -> { readonly }, through: :posts, source: :comments`.
#[model(table_name = "authors")]
#[has_many(posts: crate::ar::ij::Post, foreign_key = author_id)]
#[has_many(readonly_comments: crate::ar::ij::Comment, through = posts, source = comments, readonly)]
#[has_many(comments: crate::ar::ij::Comment, through = posts, source = comments)]
pub struct RrAuthor {
    pub id: Id<RrAuthor>,
    pub name: String,
}

/// `Post`: `belongs_to :readonly_author, -> { readonly }, class_name: "Author", foreign_key: :author_id`.
#[model(table_name = "posts")]
#[belongs_to(readonly_author: crate::ar::ij::Author, foreign_key = author_id, readonly)]
#[belongs_to(author: crate::ar::ij::Author, foreign_key = author_id)]
pub struct RrPost {
    pub id: Id<RrPost>,
    pub author_id: Option<Id<crate::ar::ij::Author>>,
    pub title: String,
}

// ---- no_touching and suppress ------------------------------------------------------------------

thread_local! {
    /// `klass.after_touch_called`: set by `RrHookedDeveloper`'s `after_touch`.
    static AFTER_TOUCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `developer.after_touch_called`: `Some(true)` once `after_touch` ran, else nil.
#[must_use]
pub fn after_touch_called() -> Option<bool> {
    AFTER_TOUCH.with(std::cell::Cell::get).then_some(true)
}

/// `Class.new(ActiveRecord::Base) { self.table_name = "developers"; after_touch { .. } }`.
#[model(table_name = "developers", callbacks)]
pub struct RrHookedDeveloper {
    pub id: Id<RrHookedDeveloper>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
}

impl Callbacks for RrHookedDeveloper {
    fn callbacks(chain: &mut loco_orm::write::callbacks::Chain<Self>) {
        chain.after_touch(|_| {
            AFTER_TOUCH.with(|called| called.set(true));
            Ok(())
        });
    }
}

/// `Notification`: `validates_presence_of :message`.
#[model(table_name = "notifications")]
pub struct RrNotification {
    pub id: Id<RrNotification>,
    #[validate(presence)]
    pub message: Option<String>,
}

/// `UserWithNotification < User`: `after_create -> { Notification.create! message: "A new user has
/// been created." }`. The hook writes through the executor of the save (D395), so a
/// `Notification.suppress` guard around the save reaches it; Rails' suppressed `create!` is a quiet
/// no-op, so the hook takes `Error::Suppressed` as done. Rails runs this in `after_create`; the hook
/// here runs before the insert (`before_save_in` is the hook that gets a write executor), which the
/// row's counts cannot tell apart.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "users", callbacks)]
pub struct RrUserWithNotification {
    pub id: Id<RrUserWithNotification>,
    #[column(secure_token)]
    pub token: Option<String>,
    #[column(secure_token(length = 36))]
    pub auth_token: Option<String>,
}

impl Callbacks for RrUserWithNotification {
    async fn before_save_in<E: loco_orm::Primary>(
        _draft: &mut Draft<'_, Self>,
        op: Op,
        db: &E,
    ) -> Result<()> {
        if op != Op::Create {
            return Ok(());
        }
        match RrNotification::new()
            .set(RrNotification::message, "A new user has been created.")
            .create()
            .on(db)
            .await
        {
            Ok(_) | Err(Error::Suppressed { .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

// ---- virtual attributes (`#[transient]`, D219) ----------------------------------------------------

/// `Pet.attr_accessor(:nickname)`, `validates_length_of :name, :nickname, minimum: 1`.
#[model(table_name = "pets")]
pub struct RrVirtualPet {
    #[primary_key]
    pub pet_id: Id<RrVirtualPet>,
    #[validate(length(minimum = 1))]
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[transient]
    #[validate(length(minimum = 1))]
    pub nickname: String,
}

/// `Interest.attr_accessor(:abbreviation)`, `validates_presence_of :topic, :abbreviation`.
#[model(table_name = "interests")]
pub struct RrPresentInterest {
    pub id: Id<RrPresentInterest>,
    #[validate(presence)]
    pub topic: Option<String>,
    #[transient]
    #[validate(presence)]
    pub abbreviation: String,
}

/// `Interest.attr_accessor(:token)`, `validates_absence_of :token`.
#[model(table_name = "interests")]
pub struct RrAbsentInterest {
    pub id: Id<RrAbsentInterest>,
    pub topic: Option<String>,
    #[transient]
    #[validate(absence)]
    pub token: String,
}

/// `klass.validates_acceptance_of(:approved)` over the `topics.approved` column.
#[model(table_name = "topics")]
pub struct RrAcceptedTopic {
    pub id: Id<RrAcceptedTopic>,
    #[validate(acceptance)]
    pub approved: Option<bool>,
}
