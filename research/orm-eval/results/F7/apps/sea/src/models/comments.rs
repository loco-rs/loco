pub use super::_entities::comments::{ActiveModel, Column, Entity, Model};
use loco_rs::prelude::*;
use sea_orm::ExprTrait as _;

use super::_entities::posts;

pub type Comments = Entity;

#[derive(Debug, Validate)]
pub struct Validator {
    #[validate(length(min = 1, message = "can't be blank"))]
    pub body: String,
}

impl Validatable for ActiveModel {
    fn validator(&self) -> Box<dyn Validate> {
        Box::new(Validator {
            body: self.body.as_ref().to_owned(),
        })
    }
}

/// `posts.comments_count += delta` (the counter cache).
async fn bump<C: ConnectionTrait>(db: &C, post_id: i64, delta: i64) -> Result<(), DbErr> {
    posts::Entity::update_many()
        .col_expr(
            posts::Column::CommentsCount,
            Expr::col(posts::Column::CommentsCount).add(delta),
        )
        .filter(posts::Column::Id.eq(post_id))
        .exec(db)
        .await?;
    Ok(())
}

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, _db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        self.validate()?;
        if !insert && self.updated_at.is_unchanged() {
            let mut this = self;
            this.updated_at = ActiveValue::Set(chrono::Utc::now().into());
            return Ok(this);
        }
        Ok(self)
    }

    async fn after_save<C>(model: Model, db: &C, insert: bool) -> std::result::Result<Model, DbErr>
    where
        C: ConnectionTrait,
    {
        if insert {
            bump(db, model.post_id, 1).await?;
        }
        Ok(model)
    }

    async fn after_delete<C>(self, db: &C) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        bump(db, *self.post_id.as_ref(), -1).await?;
        Ok(self)
    }
}
