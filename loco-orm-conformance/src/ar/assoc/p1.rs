//! Models for unit P1 (persistence gaps): managed timestamp pairs, `no_touch`, returned keys.

use loco_orm::prelude::*;

/// `Book` (`book.rb`) with Rails' timestamps: `created_at` and `updated_at` are
/// `datetime`, `updated_on` is a `date` (Active Record stamps all three). Only the columns
/// the ports read are declared.
#[model(table_name = "books")]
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
#[model(table_name = "ships")]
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

/// `PostWithPrefetchedPk` (`post.rb`): `before_create` hands the row its key (123456).
#[model(table_name = "posts", callbacks)]
pub struct PrefetchedPost {
    pub id: Id<PrefetchedPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PrefetchedPost);

impl Callbacks for PrefetchedPost {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        new.set(Self::id, Id::<Self>::new(123_456));
        Ok(())
    }
}
