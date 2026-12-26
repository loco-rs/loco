// Shared models for the compile-fail cases. Each case includes this file at its crate
// root, so diagnostics name the columns as `post::title`.

#[allow(unused_imports)]
use loco_orm::prelude::*;

#[model]
#[has_many(posts: Post)]
pub struct User {
    pub id: Id<User>,
    pub email: String,
    pub name: String,
    pub created_at: Timestamp,
}

#[model]
#[belongs_to(user: User)]
#[has_many(comments: Comment)]
pub struct Post {
    pub id: Id<Post>,
    pub user_id: Id<User>,
    pub title: String,
    pub body: Option<String>,
    #[column(default)]
    pub votes: i32,
    pub published_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(post: Post)]
#[belongs_to(author: User, foreign_key = author_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub author_id: Id<User>,
    pub body: String,
}
