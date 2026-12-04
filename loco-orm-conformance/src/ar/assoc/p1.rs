//! Models for unit P1 (persistence gaps): managed timestamp pairs, `no_touch`, returned keys.

use loco_orm::prelude::*;

/// `Book` (`book.rb`) with Rails' timestamps: `created_at` and `updated_at` are
/// `datetime`, `updated_on` is a `date` (Active Record stamps all three). Only the columns
/// the ports read are declared.
#[model(table = "books")]
pub struct StampedBook {
    pub id: Id<StampedBook, i32>,
    pub name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<Date>,
}
crate::ser_model!(StampedBook);

/// `Ship` (`ship.rb`): both timestamp pairs are `datetime`.
#[model(table = "ships")]
pub struct StampedShip {
    pub id: Id<StampedShip>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(StampedShip);
