use serde::{Deserialize, Serialize};

use crate::models::user::{Stats, User};

#[derive(Debug, Deserialize, Serialize)]
pub struct LoginView {
    pub token: String,
    pub pid: String,
    pub name: String,
}

impl LoginView {
    pub fn new(user: &User, token: &str) -> Self {
        Self {
            token: token.to_owned(),
            pid: user.pid.to_string(),
            name: user.name.clone(),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct CurrentView {
    pub pid: String,
    pub name: String,
    pub email: String,
}

impl CurrentView {
    pub fn new(user: &User) -> Self {
        Self {
            pid: user.pid.to_string(),
            name: user.name.clone(),
            email: user.email.clone(),
        }
    }
}

/// What the public sees of a user.
#[derive(Debug, Serialize)]
pub struct AuthorView {
    pub id: i64,
    pub name: String,
}

impl AuthorView {
    pub fn new(user: &User) -> Self {
        Self {
            id: user.id.into_inner(),
            name: user.name.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct StatsView {
    pub author: AuthorView,
    pub drafts: i64,
    pub published: i64,
    pub comments_received: i64,
}

impl StatsView {
    pub fn new(stats: &Stats) -> Self {
        Self {
            author: AuthorView::new(&stats.author),
            drafts: stats.drafts,
            published: stats.published,
            comments_received: stats.comments_received,
        }
    }
}
