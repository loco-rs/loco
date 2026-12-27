use laravel::model::{BelongsTo, HasMany, model};
use laravel::time::Timestamp;

#[model]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub created_at: Timestamp,

    #[has_many]
    pub posts: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    pub body: Option<String>,
    #[default]
    pub votes: i64,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
