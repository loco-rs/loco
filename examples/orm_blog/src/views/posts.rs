use loco_rs::orm::Timestamp;
use serde::Serialize;

use super::users::AuthorView;
use crate::models::{
    comment::Comment,
    post::{Detail, Listed, Post},
    tag::Tag,
    user::User,
};

#[derive(Debug, Serialize)]
pub struct TagView {
    pub id: i64,
    pub name: String,
    pub slug: String,
}

impl TagView {
    pub fn new(tag: &Tag) -> Self {
        Self {
            id: tag.id.into_inner(),
            name: tag.name.clone(),
            slug: tag.slug.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PostView {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub status: String,
    pub published_at: Option<Timestamp>,
    pub comments_count: i32,
    pub reading_minutes: Option<i32>,
    pub author: AuthorView,
    pub tags: Vec<TagView>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl PostView {
    fn base(post: &Post, author: AuthorView, tags: Vec<TagView>) -> Self {
        Self {
            id: post.id.into_inner(),
            slug: post.slug.clone(),
            title: post.title.clone(),
            status: if post.is_published() {
                "published"
            } else {
                "draft"
            }
            .to_string(),
            published_at: post.published_at,
            comments_count: post.comments_count,
            reading_minutes: post.reading_minutes,
            author,
            tags,
            created_at: post.created_at,
            updated_at: post.updated_at,
        }
    }

    pub fn new(post: &Listed) -> Self {
        let author = AuthorView::new(post.author());
        let tags = post.tags().iter().map(TagView::new).collect();
        Self::base(post, author, tags)
    }
}

#[derive(Debug, Serialize)]
pub struct CommentView {
    pub id: i64,
    pub body: String,
    pub approved: bool,
    pub author: AuthorView,
    pub created_at: Timestamp,
}

impl CommentView {
    pub fn new(comment: &Comment, author: &User) -> Self {
        Self {
            id: comment.id.into_inner(),
            body: comment.body.clone(),
            approved: comment.approved,
            author: AuthorView::new(author),
            created_at: comment.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PostDetailView {
    #[serde(flatten)]
    pub post: PostView,
    pub body: String,
    pub comments: Vec<CommentView>,
}

impl PostDetailView {
    pub fn new(post: &Detail) -> Self {
        let author = AuthorView::new(post.author());
        let tags = post.tags().iter().map(TagView::new).collect();
        let comments = post
            .comments()
            .iter()
            .map(|c| CommentView::new(c, c.author()))
            .collect();
        Self {
            post: PostView::base(post, author, tags),
            body: post.body.clone(),
            comments,
        }
    }
}
