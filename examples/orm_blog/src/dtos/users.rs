use serde::{Deserialize, Serialize};

use crate::models::users::User;

#[derive(Debug, Deserialize, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub pid: String,
    pub name: String,
}

impl LoginResponse {
    #[must_use]
    pub fn new(user: &User, token: &str) -> Self {
        Self {
            token: token.to_owned(),
            pid: user.pid.to_string(),
            name: user.name.clone(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CurrentResponse {
    pub pid: String,
    pub name: String,
    pub email: String,
}

impl From<&User> for CurrentResponse {
    fn from(user: &User) -> Self {
        Self {
            pid: user.pid.to_string(),
            name: user.name.clone(),
            email: user.email.clone(),
        }
    }
}

/// What the public sees of a user.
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
pub struct StatsDto {
    pub author: AuthorDto,
    pub drafts: i64,
    pub published: i64,
    pub comments_received: i64,
}

impl From<crate::models::users::Stats> for StatsDto {
    fn from(stats: crate::models::users::Stats) -> Self {
        Self {
            author: AuthorDto::from(&stats.author),
            drafts: stats.drafts,
            published: stats.published,
            comments_received: stats.comments_received,
        }
    }
}
