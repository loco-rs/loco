//! Unit Y1 (D123): models for the `create_with` and dirty-tracking ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Bird` (`bird.rb`): `validates_presence_of :name`.
#[model(table_name = "birds")]
pub struct YBird {
    pub id: Id<YBird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: Option<String>,
    pub pirate_id: Option<i32>,
}
crate::ser_model!(YBird);
