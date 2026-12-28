//! Unit CD (D197): the models of the `counter_cache_test.rb` rows over a polymorphic counter
//! (`Aircraft` / `Car` / `Wheel`), the `Car` that counts engines, wheels and bulbs, and the
//! `Bulb` whose counter is not used for `size` (`counter_cache: { active: false }`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Aircraft`: `has_many :wheels, as: :wheelable` (`self.pluralize_table_names = false`).
#[model(table_name = "aircraft")]
#[has_many(wheels: CdWheel, as = wheelable, counter_cache = wheels_count)]
pub struct CdAircraft {
    pub id: Id<CdAircraft>,
    pub name: Option<String>,
    #[column(default)]
    pub wheels_count: i32,
}
crate::ser_model!(CdAircraft);

/// `Car`: `has_many :engines` (`counter_cache: :engines_count` on the engine), `has_many :wheels,
/// as: :wheelable` and `has_many :bulbs`.
#[model(table_name = "cars")]
#[has_many(engines: CdEngine, foreign_key = car_id, counter_cache = engines_count)]
#[has_many(wheels: CdWheel, as = wheelable, counter_cache = wheels_count)]
#[has_many(bulbs: CdBulb, foreign_key = car_id, counter_cache = bulbs_count)]
pub struct CdCar {
    pub id: Id<CdCar>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    pub bulbs_count: Option<i32>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CdCar);

/// `Engine`: `belongs_to :my_car, class_name: "Car", foreign_key: "car_id", counter_cache:
/// :engines_count`.
#[model(table_name = "engines")]
#[belongs_to(my_car: CdCar, foreign_key = car_id, counter_cache = engines_count)]
pub struct CdEngine {
    pub id: Id<CdEngine>,
    pub car_id: Option<Id<CdCar>>,
}
crate::ser_model!(CdEngine);

/// `Wheel`: `belongs_to :wheelable, polymorphic: true, counter_cache: true`, closed over the two
/// models that have a `wheels_count` (`touch: :wheels_owned_at` is not part of these rows).
#[model(table_name = "wheels")]
pub struct CdWheel {
    pub id: Id<CdWheel>,
    pub size: Option<i32>,
    #[polymorphic(CdAircraft, CdCar, counter_cache = wheels_count)]
    pub wheelable: Option<CdWheelWheelable>,
}
crate::ser_model!(CdWheel);

fn defaulty(q: Query<CdBulb>) -> Query<CdBulb> {
    q.filter(CdBulb::name.eq("defaulty"))
}

/// `Bulb`: `default_scope { where(name: "defaulty") }`, `belongs_to :car, touch: true,
/// counter_cache: { active: false }`: the column is kept, but `size` still asks the database.
#[model(table_name = "bulbs", default_scope = defaulty)]
#[belongs_to(car: CdCar, counter_cache = bulbs_count)]
pub struct CdBulb {
    #[column(name = "ID")]
    pub id: Id<CdBulb>,
    pub car_id: Option<Id<CdCar>>,
    pub name: Option<String>,
}
crate::ser_model!(CdBulb);

/// `Topic` with `serialize :content` (a YAML hash): the column holds the document as text, which
/// the port writes and reads itself (the `JsonBook` precedent, `i3.rs`). Timestamps are managed.
#[model(table_name = "topics")]
pub struct CdTopic {
    pub id: Id<CdTopic>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub content: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

/// `enum :breed, { african: 0, australian: 1 }` of `LiveParrot`.
#[db_enum(int)]
pub enum ZdBreed {
    African = 0,
    Australian = 1,
}

/// `LiveParrot < Parrot`: `parrots` with the integer enum `breed`.
#[model(table_name = "parrots")]
pub struct CdLiveParrot {
    pub id: Id<CdLiveParrot>,
    pub name: Option<String>,
    pub breed: Option<ZdBreed>,
}

// ---- relation_test.rb: merged joins over an STI association ----------------------------------

/// The class names stored in `comments.type`.
#[db_enum]
pub enum ZdKind {
    #[stored("Comment")]
    Comment,
    #[stored("SpecialComment")]
    SpecialComment,
    #[stored("SubSpecialComment")]
    SubSpecialComment,
}

/// `Author`: `has_many :posts`.
#[model(table_name = "authors")]
#[has_many(posts: CdPost, foreign_key = author_id)]
pub struct CdAuthor {
    pub id: Id<CdAuthor>,
    pub name: String,
}
crate::ser_model!(CdAuthor);

/// `Post`: `belongs_to :author`, `has_many :special_comments`.
#[model(table_name = "posts")]
#[belongs_to(author: CdAuthor)]
#[has_many(special_comments: CdSpecialComment, foreign_key = post_id)]
#[has_many(categorizations: CdCategorization, foreign_key = category_id)]
pub struct CdPost {
    pub id: Id<CdPost>,
    pub author_id: Option<Id<CdAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(CdPost);

/// `Comment`: the STI base of `SpecialComment`.
#[model(table_name = "comments", sti(column = type_))]
#[belongs_to(post: CdPost)]
pub struct CdComment {
    pub id: Id<CdComment>,
    pub post_id: Id<CdPost>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<ZdKind>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(CdComment);

fn live(q: Query<CdSpecialComment>) -> Query<CdSpecialComment> {
    q.filter(CdSpecialComment::deleted_at.is_null())
}

/// `SpecialComment < Comment`: `default_scope { where(deleted_at: nil) }`, `has_many :ratings`
/// (and `SubSpecialComment < SpecialComment` is a descendant).
#[model(
    table_name = "comments",
    default_scope = live,
    sti(column = type_, kinds = [ZdKind::SpecialComment, ZdKind::SubSpecialComment], within = [CdComment])
)]
#[belongs_to(post: CdPost)]
#[has_many(ratings: CdRating, foreign_key = comment_id)]
pub struct CdSpecialComment {
    pub id: Id<CdSpecialComment>,
    pub post_id: Id<CdPost>,
    pub body: String,
    #[column(name = "type")]
    pub type_: ZdKind,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(CdSpecialComment);

/// `Rating`: `belongs_to :comment`.
#[model(table_name = "ratings")]
pub struct CdRating {
    pub id: Id<CdRating>,
    pub comment_id: Option<Id<CdSpecialComment>>,
}
crate::ser_model!(CdRating);

/// `Categorization`: `belongs_to :author`; `Post` reads its categorizations through
/// `foreign_key: :category_id` (`post.rb`: `has_many :categorizations, foreign_key: :category_id`).
#[model(table_name = "categorizations")]
#[belongs_to(author: CdAuthor)]
pub struct CdCategorization {
    pub id: Id<CdCategorization>,
    pub category_id: Option<i32>,
    pub post_id: Option<i32>,
    pub author_id: Option<Id<CdAuthor>>,
}
crate::ser_model!(CdCategorization);
