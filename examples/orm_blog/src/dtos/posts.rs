use loco_rs::orm::Timestamp;
use serde::Serialize;

use super::users::AuthorDto;
use crate::models::{
    comments::Comment,
    posts::{Detail, Listed, Post},
    tags::Tag,
};

#[derive(Debug, Serialize)]
pub struct TagDto {
    pub id: i64,
    pub name: String,
    pub slug: String,
}

impl From<&Tag> for TagDto {
    fn from(tag: &Tag) -> Self {
        Self {
            id: tag.id.into_inner(),
            name: tag.name.clone(),
            slug: tag.slug.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PostDto {
    pub id: i64,
    pub slug: String,
    pub title: String,
    pub status: String,
    pub published_at: Option<Timestamp>,
    pub comments_count: i32,
    pub reading_minutes: Option<i32>,
    pub author: AuthorDto,
    pub tags: Vec<TagDto>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl PostDto {
    fn base(post: &Post, author: AuthorDto, tags: Vec<TagDto>) -> Self {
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
}

impl From<Listed> for PostDto {
    fn from(post: Listed) -> Self {
        let author = AuthorDto::from(post.author());
        let tags = post.tags().iter().map(TagDto::from).collect();
        Self::base(&post, author, tags)
    }
}

#[derive(Debug, Serialize)]
pub struct CommentDto {
    pub id: i64,
    pub body: String,
    pub approved: bool,
    pub author: AuthorDto,
    pub created_at: Timestamp,
}

impl CommentDto {
    /// A comment without its loaded author (the one just written).
    #[must_use]
    pub fn new(comment: &Comment, author: AuthorDto) -> Self {
        Self {
            id: comment.id.into_inner(),
            body: comment.body.clone(),
            approved: comment.approved,
            author,
            created_at: comment.created_at,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PostDetailDto {
    #[serde(flatten)]
    pub post: PostDto,
    pub body: String,
    pub comments: Vec<CommentDto>,
}

impl From<Detail> for PostDetailDto {
    fn from(post: Detail) -> Self {
        let author = AuthorDto::from(post.author());
        let tags = post.tags().iter().map(TagDto::from).collect();
        let comments = post
            .comments()
            .iter()
            .map(|c| CommentDto::new(c, AuthorDto::from(c.author())))
            .collect();
        Self {
            post: PostDto::base(&post, author, tags),
            body: post.body.clone(),
            comments,
        }
    }
}
