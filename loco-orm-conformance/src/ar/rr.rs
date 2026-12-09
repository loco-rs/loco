//! Unit RR (D219): models of the record-level persistence ports (`has_secure_token`,
//! `normalizes`, `touch`, `touch_later`, `readonly`, `alias_attribute`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `users` with `has_secure_token` and `has_secure_token :auth_token, length: 36`.
#[model(table = "users")]
pub struct RrUser {
    pub id: Id<RrUser>,
    #[column(secure_token)]
    pub token: Option<String>,
    #[column(secure_token(length = 36))]
    pub auth_token: Option<String>,
}
crate::ser_model!(RrUser);

/// `Class.new(ActiveRecord::Base) { self.table_name = "users"; has_secure_token on: :initialize }`.
#[model(table = "users")]
pub struct RrInitUser {
    pub id: Id<RrInitUser>,
    #[column(secure_token(initialize))]
    pub token: Option<String>,
}
crate::ser_model!(RrInitUser);

/// `normalizes :name, with: -> name { name.presence&.titlecase }`.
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
fn noon(time: NaiveDateTime) -> Option<NaiveDateTime> {
    time.date().and_hms_opt(12, 0, 0)
}

/// `NormalizedAircraft < Aircraft`.
#[model(table = "aircraft")]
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
#[model(table = "developers", record_timestamps = false)]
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
#[model(table = "owners")]
pub struct RrHappyOwner {
    #[key]
    pub owner_id: Id<RrHappyOwner>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
}
crate::ser_model!(RrHappyOwner);

/// `Pet`: `belongs_to :owner, touch: :happy_at`.
#[model(table = "pets")]
#[belongs_to(owner: RrHappyOwner, foreign_key = owner_id, touch = happy_at)]
pub struct RrHappyPet {
    #[key]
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
#[model(table = "topics")]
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
#[model(table = "invoices")]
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
    crate::ar::assoc::h1::Developer
);

/// `ReadonlyNameShip`: `attr_readonly :name`.
#[model(table = "ships")]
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
#[model(table = "companies", sti(column = type_, kinds = [WhichCompany::Firm]))]
#[has_one(readonly_account: crate::ar::assoc::Account, foreign_key = firm_id, readonly)]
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
    table = "companies",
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
#[model(table = "projects")]
#[has_and_belongs_to_many(
    readonly_developers: crate::ar::assoc::h1::Developer,
    join_table = "developers_projects",
    foreign_key = "project_id",
    readonly
)]
pub struct RrProject {
    pub id: Id<RrProject>,
    pub name: Option<String>,
}

/// `Author`: `has_many :readonly_comments, -> { readonly }, through: :posts, source: :comments`.
#[model(table = "authors")]
#[has_many(posts: crate::ar::ij::Post, foreign_key = author_id)]
#[has_many(readonly_comments: crate::ar::ij::Comment, through = posts, source = comments, readonly)]
pub struct RrAuthor {
    pub id: Id<RrAuthor>,
    pub name: String,
}

/// `Post`: `belongs_to :readonly_author, -> { readonly }, class_name: "Author", foreign_key: :author_id`.
#[model(table = "posts")]
#[belongs_to(readonly_author: crate::ar::ij::Author, foreign_key = author_id, readonly)]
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
#[model(table = "developers", callbacks)]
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
#[model(table = "notifications")]
pub struct RrNotification {
    pub id: Id<RrNotification>,
    #[validate(presence)]
    pub message: Option<String>,
}

/// `UserWithNotification < User`: `after_create -> { Notification.create! message: "A new user has
/// been created." }`. The hook writes through the executor of the save (D395), so a
/// `Notification.suppress` guard around the save reaches it; Rails' suppressed `create!` is a quiet
/// no-op, so the hook takes `Error::Suppressed` as done. Rails runs this in `after_create`; the hook
/// here runs before the insert (`before_write_in` is the hook that gets a write executor), which the
/// row's counts cannot tell apart.
#[model(table = "users", callbacks)]
pub struct RrUserWithNotification {
    pub id: Id<RrUserWithNotification>,
    #[column(secure_token)]
    pub token: Option<String>,
    #[column(secure_token(length = 36))]
    pub auth_token: Option<String>,
}

impl Callbacks for RrUserWithNotification {
    async fn before_write_in<E: loco_orm::Primary>(
        _draft: &mut Draft<'_, Self>,
        op: Op,
        db: &E,
    ) -> Result<()> {
        if op != Op::Create {
            return Ok(());
        }
        match RrNotification::new()
            .message("A new user has been created.")
            .create(db)
            .await
        {
            Ok(_) | Err(Error::Suppressed { .. }) => Ok(()),
            Err(e) => Err(e),
        }
    }
}

// ---- virtual attributes (`#[transient]`, D219) ----------------------------------------------------

/// `Pet.attr_accessor(:nickname)`, `validates_length_of :name, :nickname, minimum: 1`.
#[model(table = "pets")]
pub struct RrVirtualPet {
    #[key]
    pub pet_id: Id<RrVirtualPet>,
    #[validate(length(min = 1))]
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[transient]
    #[validate(length(min = 1))]
    pub nickname: String,
}

/// `Interest.attr_accessor(:abbreviation)`, `validates_presence_of :topic, :abbreviation`.
#[model(table = "interests")]
pub struct RrPresentInterest {
    pub id: Id<RrPresentInterest>,
    #[validate(presence)]
    pub topic: Option<String>,
    #[transient]
    #[validate(presence)]
    pub abbreviation: String,
}

/// `Interest.attr_accessor(:token)`, `validates_absence_of :token`.
#[model(table = "interests")]
pub struct RrAbsentInterest {
    pub id: Id<RrAbsentInterest>,
    pub topic: Option<String>,
    #[transient]
    #[validate(absence)]
    pub token: String,
}

/// `klass.validates_acceptance_of(:approved)` over the `topics.approved` column.
#[model(table = "topics")]
pub struct RrAcceptedTopic {
    pub id: Id<RrAcceptedTopic>,
    #[validate(acceptance)]
    pub approved: Option<bool>,
}

// ---- a user attribute type (`relation_test.rb` `EnsureRoundTripTypeCasting`, D219) --------------

use loco_orm::types::{Attr, AttributeInput, AttributeType};

/// `EnsureRoundTripTypeCasting < Type::Value`: each hook refuses (Rails `raise value`) anything
/// but the value the round trip hands it, so a write that skips `cast`/`serialize`, or a read
/// that skips `deserialize`, fails.
pub struct EnsureRoundTrip;

impl AttributeType for EnsureRoundTrip {
    type Value = String;
    type Db = String;
    fn cast(input: AttributeInput) -> loco_orm::Result<Option<String>> {
        match input {
            AttributeInput::Text(t) if t == "value from user" => Ok(Some("cast value".to_owned())),
            other => panic!("cast of {other:?}"),
        }
    }
    fn deserialize(db: String) -> String {
        assert_eq!(db, "type cast for database", "deserialize of {db}");
        "type cast from database".to_owned()
    }
    fn serialize(value: &String) -> String {
        assert_eq!(value, "cast value", "serialize of {value}");
        "type cast for database".to_owned()
    }
}

/// `UpdateAllTestModel`: `posts` with `attribute :body, EnsureRoundTripTypeCasting.new`.
#[model(table = "posts")]
pub struct RrCastPost {
    pub id: Id<RrCastPost>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: Option<Attr<EnsureRoundTrip>>,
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
crate::ser_model!(RrCastPost);
