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
