use loco_rs::orm::{Page, Timestamp};
use serde::Serialize;

use crate::models::{
    comments::Comment,
    posts::{Detailed, Listed, Post},
    users::User,
};

#[derive(Debug, Serialize)]
pub struct AuthorDto {
    pub id: i64,
    pub name: String,
}

impl From<&User> for AuthorDto {
    fn from(user: &User) -> Self {
        Self {
            id: user.id.into_inner(),
            name: user.name.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PostDto {
    pub id: i64,
    pub title: String,
    pub slug: String,
    pub content: String,
    pub published_at: Option<Timestamp>,
    pub comments_count: i32,
    pub author: AuthorDto,
    pub tags: Vec<String>,
}

impl PostDto {
    fn new(post: &Post, author: &User, mut tags: Vec<String>) -> Self {
        tags.sort();
        Self {
            id: post.id.into_inner(),
            title: post.title.clone(),
            slug: post.slug.clone(),
            content: post.content.clone(),
            published_at: post.published_at,
            comments_count: post.comments_count,
            author: AuthorDto::from(author),
            tags,
        }
    }
}

impl From<Listed> for PostDto {
    fn from(post: Listed) -> Self {
        let tags = post.tags().iter().map(|t| t.name.clone()).collect();
        Self::new(&post, post.author(), tags)
    }
}

#[derive(Debug, Serialize)]
pub struct CommentDto {
    pub id: i64,
    pub body: String,
    pub author: AuthorDto,
}

impl CommentDto {
    pub fn new(comment: &Comment, author: &User) -> Self {
        Self {
            id: comment.id.into_inner(),
            body: comment.body.clone(),
            author: AuthorDto::from(author),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PostDetailDto {
    #[serde(flatten)]
    pub post: PostDto,
    pub comments: Vec<CommentDto>,
}

impl From<Detailed> for PostDetailDto {
    fn from(post: Detailed) -> Self {
        let tags = post.tags().iter().map(|t| t.name.clone()).collect();
        let comments = post
            .comments()
            .iter()
            .map(|c| CommentDto::new(c, c.author()))
            .collect();
        Self {
            post: PostDto::new(&post, post.author(), tags),
            comments,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Meta {
    pub page: u64,
    pub per_page: u64,
    pub total: u64,
    pub total_pages: u64,
}

#[derive(Debug, Serialize)]
pub struct Feed {
    pub data: Vec<PostDto>,
    pub meta: Meta,
}

impl From<Page<Listed>> for Feed {
    fn from(page: Page<Listed>) -> Self {
        Self {
            meta: Meta {
                page: page.page,
                per_page: page.page_size,
                total: page.total_items,
                total_pages: page.total_pages,
            },
            data: page.items.into_iter().map(PostDto::from).collect(),
        }
    }
}
