pub use super::_entities::posts::{ActiveModel, Column, Entity, Model};
use loco_rs::prelude::*;
use sea_orm::{JoinType, LoaderTrait, QueryOrder, QuerySelect, QueryTrait, RelationTrait, Select};
use serde::Deserialize;

use super::{
    _entities::{comments, post_tags, tags, users},
    validation::taken,
};

pub type Posts = Entity;

#[derive(Debug, Validate)]
pub struct Validator {
    #[validate(length(min = 1, max = 200, message = "must be 1 to 200 characters"))]
    pub title: String,
    #[validate(length(min = 1, message = "can't be blank"))]
    pub content: String,
}

impl Validatable for ActiveModel {
    fn validator(&self) -> Box<dyn Validate> {
        Box::new(Validator {
            title: self.title.as_ref().to_owned(),
            content: self.content.as_ref().to_owned(),
        })
    }
}

/// "Hello, World!" -> "hello-world"
#[must_use]
pub fn parameterize(s: &str) -> String {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

#[async_trait::async_trait]
impl ActiveModelBehavior for ActiveModel {
    async fn before_save<C>(self, db: &C, insert: bool) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        let mut this = self;
        if insert {
            this.comments_count = ActiveValue::Set(0);
            if this.slug.is_not_set() || this.slug.as_ref().is_empty() {
                this.slug = ActiveValue::Set(parameterize(this.title.as_ref()));
            }
        }
        this.validate()?;
        let mut same_slug = Entity::find().filter(Column::Slug.eq(this.slug.as_ref().as_str()));
        if !insert {
            same_slug = same_slug.filter(Column::Id.ne(*this.id.as_ref()));
        }
        if this.slug.as_ref().is_empty() || same_slug.one(db).await?.is_some() {
            return Err(taken("slug"));
        }
        if !insert && this.updated_at.is_unchanged() {
            this.updated_at = ActiveValue::Set(chrono::Utc::now().into());
        }
        Ok(this)
    }

    /// `dependent: destroy`: comments go one by one so their callbacks run.
    async fn before_delete<C>(self, db: &C) -> std::result::Result<Self, DbErr>
    where
        C: ConnectionTrait,
    {
        let id = *self.id.as_ref();
        for comment in comments::Entity::find()
            .filter(comments::Column::PostId.eq(id))
            .all(db)
            .await?
        {
            comment.delete(db).await?;
        }
        post_tags::Entity::delete_many()
            .filter(post_tags::Column::PostId.eq(id))
            .exec(db)
            .await?;
        Ok(self)
    }
}

#[derive(Debug, Deserialize)]
pub struct NewPost {
    pub title: String,
    pub content: String,
    pub author_id: i64,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub publish: bool,
}

#[derive(Debug, Deserialize)]
pub struct PostPatch {
    pub title: Option<String>,
    pub content: Option<String>,
}

/// A post with what the feed shows next to it.
pub struct Listed {
    pub post: Model,
    pub author: users::Model,
    pub tags: Vec<tags::Model>,
}

pub struct Detailed {
    pub listed: Listed,
    pub comments: Vec<(comments::Model, users::Model)>,
}

pub struct Page {
    pub items: Vec<Listed>,
    pub page: u64,
    pub per_page: u64,
    pub total: u64,
    pub total_pages: u64,
}

impl Entity {
    #[must_use]
    pub fn published() -> Select<Self> {
        Self::find().filter(Column::PublishedAt.lte(chrono::Utc::now().fixed_offset()))
    }

    #[must_use]
    pub fn recent(self_: Select<Self>) -> Select<Self> {
        self_
            .order_by_desc(Column::PublishedAt)
            .order_by_desc(Column::Id)
    }

    #[must_use]
    pub fn tagged(name: &str) -> Condition {
        let ids = post_tags::Entity::find()
            .select_only()
            .column(post_tags::Column::PostId)
            .join(JoinType::InnerJoin, post_tags::Relation::Tags.def())
            .filter(tags::Column::Name.eq(name))
            .into_query();
        Condition::all().add(Column::Id.in_subquery(ids))
    }

    /// Published, newest first, optionally tagged; authors and tags loaded in one query each.
    ///
    /// # Errors
    /// When a query fails.
    pub async fn feed(
        db: &DatabaseConnection,
        page: u64,
        per_page: u64,
        tag: Option<&str>,
    ) -> ModelResult<Page> {
        let mut query = Self::recent(Self::published());
        if let Some(tag) = tag {
            query = query.filter(Self::tagged(tag));
        }
        let paginator = query.paginate(db, per_page);
        let counts = paginator.num_items_and_pages().await?;
        let posts = paginator.fetch_page(page.saturating_sub(1)).await?;
        let authors = posts.load_one(users::Entity, db).await?;
        let tags = posts
            .load_many_to_many(tags::Entity, post_tags::Entity, db)
            .await?;
        let items = posts
            .into_iter()
            .zip(authors)
            .zip(tags)
            .filter_map(|((post, author), tags)| {
                Some(Listed {
                    post,
                    author: author?,
                    tags,
                })
            })
            .collect();
        Ok(Page {
            items,
            page,
            per_page,
            total: counts.number_of_items,
            total_pages: counts.number_of_pages,
        })
    }

    /// One post with author, tags, and comments (each with its author).
    ///
    /// # Errors
    /// `EntityNotFound` when there is no such post.
    pub async fn find_detailed(db: &DatabaseConnection, id: i64) -> ModelResult<Detailed> {
        let post = Self::find_by_id(id)
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)?;
        let author = post
            .find_related(users::Entity)
            .one(db)
            .await?
            .ok_or(ModelError::EntityNotFound)?;
        let tags = post.find_related(tags::Entity).all(db).await?;
        let comments = post
            .find_related(comments::Entity)
            .order_by_asc(comments::Column::Id)
            .all(db)
            .await?;
        let authors = comments.load_one(users::Entity, db).await?;
        let comments = comments
            .into_iter()
            .zip(authors)
            .filter_map(|(c, a)| Some((c, a?)))
            .collect();
        Ok(Detailed {
            listed: Listed { post, author, tags },
            comments,
        })
    }

    /// Create the post and attach its tags (created on demand) in one transaction.
    ///
    /// # Errors
    /// Any validation or query failure; nothing is persisted then.
    pub async fn create_with_tags(db: &DatabaseConnection, new: &NewPost) -> ModelResult<Model> {
        let txn = db.begin().await?;
        let post = ActiveModel {
            author_id: ActiveValue::Set(new.author_id),
            title: ActiveValue::Set(new.title.clone()),
            content: ActiveValue::Set(new.content.clone()),
            published_at: ActiveValue::Set(new.publish.then(|| chrono::Utc::now().fixed_offset())),
            ..Default::default()
        }
        .insert(&txn)
        .await?;
        for name in &new.tags {
            let tag = tags::Entity::first_or_create(&txn, name).await?;
            post_tags::ActiveModel {
                post_id: ActiveValue::Set(post.id),
                tag_id: ActiveValue::Set(tag.id),
            }
            .insert(&txn)
            .await?;
        }
        txn.commit().await?;
        Ok(post)
    }
}

impl Model {
    /// Apply a partial update and save.
    ///
    /// # Errors
    /// Validation or query failures.
    pub async fn update_with(
        self,
        db: &DatabaseConnection,
        patch: &PostPatch,
    ) -> ModelResult<Self> {
        let mut active = self.into_active_model();
        if let Some(title) = &patch.title {
            active.title = ActiveValue::Set(title.clone());
        }
        if let Some(content) = &patch.content {
            active.content = ActiveValue::Set(content.clone());
        }
        Ok(active.update(db).await?)
    }
}
