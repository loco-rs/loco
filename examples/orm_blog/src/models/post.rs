use loco_rs::prelude::*;
use serde::Deserialize;

use super::{
    comment::{comment, Comment},
    tag::Tag,
    user::User,
};

#[db_enum(text, crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PostStatus {
    Draft,
    Published,
}

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(author: User)]
#[has_many(comments: Comment, dependent = delete)]
#[has_and_belongs_to_many(tags: Tag, join_table = "posts_tags")]
pub struct Post {
    pub id: Id<Post>,
    #[validate(length(minimum = 1, maximum = 200))]
    pub title: String,
    #[validate(uniqueness)]
    pub slug: String,
    pub body: String,
    #[column(default)]
    pub status: PostStatus,
    pub published_at: Option<Timestamp>,
    #[column(default)]
    pub comments_count: i32,
    pub reading_minutes: Option<i32>,
}

/// `POST /api/posts`.
#[derive(Debug, Deserialize)]
pub struct CreateParams {
    pub title: String,
    pub body: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// `PATCH /api/posts/{id}`: every field optional.
#[derive(Debug, Default, Deserialize)]
pub struct UpdateParams {
    pub title: Option<String>,
    pub body: Option<String>,
    pub tags: Option<Vec<String>>,
}

/// The filters of `GET /api/posts` and `GET /api/tags/{slug}/posts`.
#[derive(Debug, Default, Deserialize)]
pub struct Listing {
    pub tag: Option<String>,
    pub author: Option<i64>,
}

/// `Post::query().includes(author).includes(tags)`: what the index renders.
pub type Listed = post::With<(post::author, post::tags)>;

/// The show page: author, tags and the approved comments with their authors.
pub type Detail = post::With<(
    post::author,
    post::tags,
    Nested<post::comments, (comment::author,)>,
)>;

/// Lowercase letters, digits and dashes.
#[must_use]
pub fn slugify(text: &str) -> String {
    let mut slug = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').to_string()
}

/// The caller is not the post's author: 403.
#[derive(Debug)]
pub struct NotAuthor;

impl std::fmt::Display for NotAuthor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("only the author can do that")
    }
}

impl std::error::Error for NotAuthor {}

impl loco_rs::errors::HttpError for NotAuthor {
    fn status(&self) -> StatusCode {
        StatusCode::FORBIDDEN
    }
}

impl Post {
    /// The post if `user` wrote it, else 403.
    pub fn owned_by(self, user: &User) -> std::result::Result<Self, NotAuthor> {
        if self.author_id == user.id {
            Ok(self)
        } else {
            Err(NotAuthor)
        }
    }

    pub async fn find_by_slug(slug: &str) -> orm::Result<Option<Post>> {
        Self::find_by(Self::slug.eq(slug)).await
    }

    pub async fn find_listed(id: Id<Post>) -> orm::Result<Listed> {
        Self::filter(Self::id.eq(id))
            .includes(Self::author)
            .includes(Self::tags)
            .first()
            .await
            .required()
    }

    /// `GET /api/posts/{slug}`.
    pub async fn find_detail(slug: &str, viewer: Option<&User>) -> orm::Result<Option<Detail>> {
        // Drafts are visible to their author only.
        let visible = match viewer {
            Some(user) => Self::status.eq(PostStatus::Published) | Self::author_id.eq(user.id),
            None => Self::status.eq(PostStatus::Published),
        };
        Self::filter(Self::slug.eq(slug))
            .filter(visible)
            .includes(Self::author)
            .includes(Self::tags)
            .includes(
                Self::comments
                    .filter(Comment::approved.eq(true))
                    .order(Comment::id)
                    .includes(Comment::author),
            )
            .first()
            .await
    }

    /// A slug from `title` that no post has yet: `my-post`, `my-post-2`, ...
    async fn free_slug(title: &str) -> orm::Result<String> {
        let base = slugify(title);
        let base = if base.is_empty() {
            "post".to_string()
        } else {
            base
        };
        let mut slug = base.clone();
        let mut n = 1;
        while Self::find_by(Self::slug.eq(&slug)).await?.is_some() {
            n += 1;
            slug = format!("{base}-{n}");
        }
        Ok(slug)
    }

    /// A draft of `author`, with its tags, in one transaction.
    pub async fn create_draft(author: &User, params: &CreateParams) -> orm::Result<Post> {
        orm::transaction(async |_| {
            let slug = Self::free_slug(&params.title).await?;
            let post = Post::new()
                .set(Post::author_id, author.id)
                .set(Post::title, &params.title)
                .set(Post::slug, slug)
                .set(Post::body, &params.body)
                .create()
                .await?;
            let tags = Tag::find_or_create_all(&params.tags).await?;
            post.assoc(Post::tags).replace(&tags).await?;
            Ok(post)
        })
        .await
    }

    /// Applies the fields that are present; `tags` replaces the whole set.
    pub async fn update_with(self, params: &UpdateParams) -> orm::Result<Post> {
        orm::transaction(async |_| {
            let post = self
                .change()
                .set_some(Post::title, params.title.as_deref())
                .set_some(Post::body, params.body.as_deref())
                .update()
                .await?;
            if let Some(names) = &params.tags {
                let tags = Tag::find_or_create_all(names).await?;
                post.assoc(Post::tags).replace(&tags).await?;
            }
            Ok(post)
        })
        .await
    }

    /// `status = published`, `published_at = now` (the app's clock).
    pub async fn publish(self) -> orm::Result<Post> {
        self.change()
            .set(Post::status, PostStatus::Published)
            .set(Post::published_at, Some(loco_rs::clock::now()))
            .update()
            .await
    }

    #[must_use]
    pub fn is_published(&self) -> bool {
        matches!(self.status, PostStatus::Published)
    }

    /// Words of the body at 200 words a minute, at least one minute (what `ReadingTimeJob` stores).
    pub async fn set_reading_time(self) -> orm::Result<Post> {
        let words = self.body.split_whitespace().count();
        let minutes = i32::try_from(words.div_ceil(200).max(1)).unwrap_or(i32::MAX);
        self.change()
            .set(Post::reading_minutes, Some(minutes))
            .update()
            .await
    }

    /// Deletes the drafts last touched more than `days` days ago; the number deleted.
    pub async fn prune_drafts(days: i64) -> orm::Result<u64> {
        let cutoff = loco_rs::clock::now() - chrono::Duration::days(days);
        Self::filter(Self::status.eq(PostStatus::Draft) & Self::updated_at.lt(cutoff))
            .delete_all()
            .await
    }

    /// Published posts, newest first, filtered by the optional tag and author.
    pub async fn published_page(
        listing: &Listing,
        page: u64,
        page_size: u64,
    ) -> orm::Result<Page<Listed>> {
        Self::filter(Self::status.eq(PostStatus::Published))
            .filter(
                listing
                    .tag
                    .as_deref()
                    .map(|tag| Self::tags.any(Tag::slug.eq(tag))),
            )
            .filter(
                listing
                    .author
                    .map(|author| Self::author_id.eq(Id::<User>::new(author))),
            )
            .order(Self::published_at.desc())
            .order(Self::id.desc())
            .includes(Self::author)
            .includes(Self::tags)
            .paginate(page, page_size)
            .await
    }
}
