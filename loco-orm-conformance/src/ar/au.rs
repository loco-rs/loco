//! Unit AU (D209): the models of the autosave-through, autosave-callback-interleave and
//! association-callback rows.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` as `category.rb` reads it.
#[model(table = "authors")]
pub struct AuAuthor {
    pub id: Id<AuAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(AuAuthor);

/// `Category`: `has_many :categorizations`, `has_many :authors, through: :categorizations`,
/// over a `Categorization` that `repair_validations` made always invalid.
#[model(table = "categories")]
#[has_many(categorizations: StrictCategorization, foreign_key = category_id)]
#[has_many(authors: AuAuthor, through = categorizations, source = author)]
pub struct StrictCategory {
    pub id: Id<StrictCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(StrictCategory);

/// `Categorization.validate { |r| r.errors.add(:base, "Invalid Categorization") }`.
#[model(table = "categorizations", callbacks)]
#[belongs_to(category: StrictCategory, foreign_key = category_id)]
#[belongs_to(author: AuAuthor, foreign_key = author_id)]
pub struct StrictCategorization {
    pub id: Id<StrictCategorization>,
    pub category_id: Option<Id<StrictCategory>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i32>,
    pub author_id: Option<Id<AuAuthor>>,
    pub special: Option<bool>,
}
crate::ser_model!(StrictCategorization);

impl Callbacks for StrictCategorization {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.validate(|_, errors| errors.add_base("categorization", "Invalid Categorization"));
    }
}

// ---- `Car` with stored bulbs and tires attached to a new car ----------------------------------

/// `Car`: `has_many :bulbs`, `has_many :tires`.
#[model(table = "cars")]
#[has_many(bulbs: crate::ar::hm::HmBulb, foreign_key = car_id)]
#[has_many(tires: AuTire, foreign_key = car_id)]
pub struct AuCar {
    pub id: Id<AuCar>,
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
crate::ser_model!(AuCar);

/// `Tire`: `belongs_to :car`.
#[model(table = "tires")]
#[belongs_to(car: AuCar, foreign_key = car_id)]
pub struct AuTire {
    pub id: Id<AuTire>,
    pub car_id: Option<Id<AuCar>>,
}
crate::ser_model!(AuTire);
