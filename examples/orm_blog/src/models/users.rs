use async_trait::async_trait;
use loco_rs::{
    auth::jwt,
    hash,
    prelude::{
        sql::{count, sum},
        *,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::Map;

use super::{
    comments::Comment,
    posts::{Post, PostStatus},
};

#[derive(Debug, Deserialize, Serialize)]
pub struct LoginParams {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct RegisterParams {
    pub email: String,
    pub password: String,
    pub name: String,
}

/// A new user's API key: `lo-` and a random UUID.
fn new_api_key() -> String {
    format!("lo-{}", Uuid::new_v4())
}

#[model(crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(comments: Comment, foreign_key = author_id)]
pub struct User {
    pub id: Id<User>,
    #[column(generate = Uuid::new_v4)]
    pub pid: Uuid,
    #[validate(uniqueness)]
    pub email: String,
    pub password: String,
    #[column(generate = new_api_key)]
    pub api_key: String,
    #[validate(length(minimum = 2))]
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[async_trait]
impl Authenticable for User {
    async fn find_by_api_key(api_key: &str, db: &Db) -> ModelResult<Self> {
        Ok(Self::find_by(Self::api_key.eq(api_key))
            .on(db)
            .await
            .required()?)
    }

    async fn find_by_claims_key(claims_key: &str, db: &Db) -> ModelResult<Self> {
        Self::find_by_pid(claims_key, db).await
    }
}

impl User {
    pub async fn find_by_email(email: &str, db: &Db) -> orm::Result<Option<User>> {
        Self::find_by(Self::email.eq(email)).on(db).await
    }

    pub async fn find_by_pid(pid: &str, db: &Db) -> ModelResult<User> {
        let pid = Uuid::parse_str(pid).map_err(|_| ModelError::EntityNotFound)?;
        Ok(Self::find_by(Self::pid.eq(pid)).on(db).await.required()?)
    }

    /// Hashes the password and generates the `pid` and the `api_key`.
    pub async fn create_with_password(params: &RegisterParams, db: &Db) -> ModelResult<User> {
        let password = hash::hash_password(&params.password).map_err(ModelError::wrap)?;
        Ok(User::new()
            .set(User::email, &params.email)
            .set(User::password, password)
            .set(User::name, &params.name)
            .create()
            .on(db)
            .await?)
    }

    #[must_use]
    pub fn verify_password(&self, password: &str) -> bool {
        hash::verify_password(password, &self.password)
    }

    pub fn generate_jwt(&self, secret: &str, expiration: u64) -> ModelResult<String> {
        jwt::JWT::new(secret)
            .generate_token(expiration, self.pid.to_string(), Map::new())
            .map_err(ModelError::from)
    }
}

/// `GET /api/authors/{id}/stats`.
#[derive(Debug)]
pub struct Stats {
    pub author: User,
    pub drafts: i64,
    pub published: i64,
    pub comments_received: i64,
}

impl User {
    /// Posts per status (one grouped query) and the comments the posts received.
    pub async fn stats(self, db: &Db) -> orm::Result<Stats> {
        let per_status: Vec<(PostStatus, i64)> = self
            .related(User::posts)
            .group(Post::status)
            .select((Post::status, count()))
            .all()
            .on(db)
            .await?;
        let comments: Option<i64> = self
            .related(User::posts)
            .select(sum(Post::comments_count))
            .one()
            .on(db)
            .await?;
        let of = |wanted: PostStatus| {
            per_status
                .iter()
                .find(|(status, _)| *status == wanted)
                .map_or(0, |(_, n)| *n)
        };
        Ok(Stats {
            drafts: of(PostStatus::Draft),
            published: of(PostStatus::Published),
            comments_received: comments.unwrap_or(0),
            author: self,
        })
    }
}
