pub use super::_entities::users::{ActiveModel, Column, Entity, Model};
use sea_orm::entity::prelude::*;

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    pub async fn find_by_email<C: ConnectionTrait>(db: &C, email: &str) -> Result<Option<Self>, DbErr> {
        Entity::find().filter(Column::Email.eq(email)).one(db).await
    }
}
