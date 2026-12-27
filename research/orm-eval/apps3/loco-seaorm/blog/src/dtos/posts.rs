use serde::Serialize;

use crate::models::{
    _entities::{comments, users},
    posts::{Detailed, Listed, Page},
};

#[derive(Debug, Serialize)]
pub struct AuthorDto {
    pub id: i64,
    pub name: String,
}

impl From<&users::Model> for AuthorDto {
    fn from(user: &users::Model) -> Self {
        Self {
            id: user.id,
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
    pub published_at: Option<String>,
    pub comments_count: i64,
    pub author: AuthorDto,
    pub tags: Vec<String>,
}

impl From<&Listed> for PostDto {
    fn from(l: &Listed) -> Self {
        let mut tags: Vec<String> = l.tags.iter().map(|t| t.name.clone()).collect();
        tags.sort();
        Self {
            id: l.post.id,
            title: l.post.title.clone(),
            slug: l.post.slug.clone(),
            content: l.post.content.clone(),
            published_at: l.post.published_at.map(|t| t.to_rfc3339()),
            comments_count: l.post.comments_count,
            author: AuthorDto::from(&l.author),
            tags,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CommentDto {
    pub id: i64,
    pub body: String,
    pub author: AuthorDto,
}

impl CommentDto {
    pub fn new(comment: &comments::Model, author: &users::Model) -> Self {
        Self {
            id: comment.id,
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

impl From<&Detailed> for PostDetailDto {
    fn from(d: &Detailed) -> Self {
        Self {
            post: PostDto::from(&d.listed),
            comments: d
                .comments
                .iter()
                .map(|(c, a)| CommentDto::new(c, a))
                .collect(),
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

impl From<&Page> for Feed {
    fn from(page: &Page) -> Self {
        Self {
            meta: Meta {
                page: page.page,
                per_page: page.per_page,
                total: page.total,
                total_pages: page.total_pages,
            },
            data: page.items.iter().map(PostDto::from).collect(),
        }
    }
}
