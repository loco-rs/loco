pub use super::_entities::posts::{ActiveModel, Column, Entity, Model};
use sea_orm::entity::prelude::*;

// NOTE: Loco's generated models/<name>.rs adds a `before_save` that bumps
// `updated_at` on update; omitted here so the scenario's UPDATE is title-only.
impl ActiveModelBehavior for ActiveModel {}
