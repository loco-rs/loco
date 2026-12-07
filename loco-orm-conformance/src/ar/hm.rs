//! Unit HM (D201): the models of the `has_many_associations_test` remainder.
//!
//! - `HmCar` / `HmBulb`: `Car#all_bulbs` and its kin read past `Bulb`'s default scope.
//! - `HmPost` / `HmComment`: `Post#comments` with the counter cache of `Comment#post`.
//! - `HmFirm` / `HmClient`: `Firm#clients, dependent: :destroy` where one client's destroy fails.
//! - `HmTopic`: `Topic#replies, dependent: :destroy` over `parent_id`, three levels deep.
#![allow(missing_docs)]

use loco_orm::prelude::*;
use std::sync::atomic::{AtomicI64, Ordering};

fn defaulty(q: Query<HmBulb>) -> Query<HmBulb> {
    q.filter(HmBulb::name.eq("defaulty"))
}

/// `Car`: `has_many :bulbs`, and the relations whose scope removes or replaces the default scope
/// of `Bulb` (`car.rb`: `all_bulbs`, `other_bulbs`, `old_bulbs`, `all_bulbs2`).
#[model(table = "cars")]
#[has_many(bulbs: HmBulb, foreign_key = car_id)]
#[has_many(all_bulbs: HmBulb, foreign_key = car_id, scope = |q| q.unscope(HmBulb::name))]
#[has_many(other_bulbs: HmBulb, foreign_key = car_id, scope = |q| q.unscope(HmBulb::name).filter(HmBulb::name.eq("other")))]
#[has_many(old_bulbs: HmBulb, foreign_key = car_id, scope = |q| q.rewhere(HmBulb::name.eq("old")))]
#[has_many(all_bulbs2: HmBulb, foreign_key = car_id, scope = |q| q.unscope(HmBulb::name))]
pub struct HmCar {
    pub id: Id<HmCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(HmCar);

/// `Bulb`: `default_scope { where(name: "defaulty") }`, `belongs_to :car`.
#[model(table = "bulbs", default_scope = defaulty)]
#[belongs_to(car: HmCar)]
pub struct HmBulb {
    #[column(name = "ID")]
    pub id: Id<HmBulb>,
    pub car_id: Option<Id<HmCar>>,
    pub name: Option<String>,
    #[column(default)]
    pub frickinawesome: Option<bool>,
    pub color: Option<String>,
}
crate::ser_model!(HmBulb);

/// `Post#comments` (`has_many :comments`, its inverse is `Comment#post`, which keeps the counter
/// `legacy_comments_count`).
#[model(table = "posts")]
#[has_many(comments: HmComment, foreign_key = post_id, inverse_of = post)]
pub struct HmPost {
    pub id: Id<HmPost>,
    pub title: String,
    pub body: String,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
}
crate::ser_model!(HmPost);

#[model(table = "comments")]
#[belongs_to(post: HmPost, counter_cache = legacy_comments_count)]
pub struct HmComment {
    pub id: Id<HmComment>,
    pub post_id: Id<HmPost>,
    pub body: String,
}
crate::ser_model!(HmComment);

/// The key of the one client whose destroy raises (Rails overrides `overwrite_to_raise` on one
/// instance: `clients.last.instance_eval { def overwrite_to_raise() raise .. end }`).
pub static RAISING_CLIENT: AtomicI64 = AtomicI64::new(0);

/// `Firm`: `has_many :clients, -> { order "id" }, dependent: :destroy`.
#[model(table = "companies")]
#[has_many(clients: HmClient, foreign_key = firm_id, dependent = delete, scope = |q| q.filter(HmClient::type_.eq("Client")).order_by(HmClient::id.asc()))]
pub struct HmFirm {
    pub id: Id<HmFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(HmFirm);

/// `Client < Company`: `before_destroy :overwrite_to_raise`, which raises on the one instance
/// the test picked.
#[model(table = "companies", callbacks)]
#[belongs_to(firm: HmFirm)]
pub struct HmClient {
    pub id: Id<HmClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<HmFirm>>,
    pub name: Option<String>,
}
crate::ser_model!(HmClient);

impl Callbacks for HmClient {
    fn before_delete(&self) -> Result<()> {
        if *self.id.get() == RAISING_CLIENT.load(Ordering::SeqCst) {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }
}

/// `Topic`: `has_many :replies, dependent: :destroy, foreign_key: "parent_id"`; a `Reply` is a
/// `Topic` (`Reply < Topic`), so a reply has replies of its own.
#[model(table = "topics")]
#[has_many(replies: HmTopic, foreign_key = parent_id, dependent = delete, counter_cache = replies_count)]
#[belongs_to(parent: HmTopic, foreign_key = parent_id, counter_cache = replies_count)]
pub struct HmTopic {
    pub id: Id<HmTopic>,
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
    pub parent_id: Option<Id<HmTopic>>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(HmTopic);

/// `Author`: `has_many :essays, primary_key: :name, as: :writer` (`writer_id` holds the author's
/// name; the `writer_type` test is the relation's own filter).
#[model(table = "authors")]
#[has_many(essays: crate::schema::e::Essay, foreign_key = writer_id, primary_key = name, scope = |q| q.filter(crate::schema::e::Essay::writer_type.eq("Author")))]
pub struct HmAuthor {
    pub id: Id<HmAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(HmAuthor);
