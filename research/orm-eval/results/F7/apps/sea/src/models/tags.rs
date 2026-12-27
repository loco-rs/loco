pub use super::_entities::tags::{ActiveModel, Column, Entity, Model};
use loco_rs::prelude::*;

use super::validation::taken;

pub type Tags = Entity;

#[derive(Debug, Validate)]
pub struct Validator {
    #[validate(length(min = 1, max = 30, message = "must be 1 to 30 characters"))]
    pub name: String,
}

impl Validatable for ActiveModel {
    fn validator(&self) -> Box<dyn Validate> {
        Box::new(Validator {
            name: self.name.as_ref().to_owned(),
        })
    }
}

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        self.validate()?;
        let mut taken_by = Entity::find().filter(Column::Name.eq(self.name.as_ref().as_str()));
        if !insert {
            taken_by = taken_by.filter(Column::Id.ne(*self.id.as_ref()));
        }
        if taken_by.one(db).await?.is_some() {
            return Err(taken("name"));
        }
        if !insert && self.updated_at.is_unchanged() {
            let mut this = self;
            this.updated_at = ActiveValue::Set(chrono::Utc::now().into());
            return Ok(this);
        }
        Ok(self)
    }
}

impl Entity {
    /// Find the tag called `name` or create it.
    ///
    /// # Errors
    /// When the name is invalid or the query fails.
    pub async fn first_or_create<C: ConnectionTrait>(db: &C, name: &str) -> Result<Model, DbErr> {
        if let Some(tag) = Self::find().filter(Column::Name.eq(name)).one(db).await? {
            return Ok(tag);
        }
        ActiveModel {
            name: ActiveValue::Set(name.to_string()),
            ..Default::default()
        }
        .insert(db)
        .await
    }
}
