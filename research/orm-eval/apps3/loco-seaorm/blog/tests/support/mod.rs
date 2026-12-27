#![allow(dead_code)]
use blog::models::_entities::{comments, posts, tags, users};
use chrono::{Duration, Utc};
use sea_orm::{ActiveModelTrait, ActiveValue::Set, DatabaseConnection};

pub async fn user(db: &DatabaseConnection, name: &str) -> users::Model {
    users::ActiveModel {
        name: Set(name.into()),
        email: Set(format!("{}@example.com", name.to_lowercase())),
        password: Set("secret".into()),
        ..Default::default()
    }
    .insert(db)
    .await
    .expect("user")
}

pub async fn draft(db: &DatabaseConnection, author: &users::Model, title: &str) -> posts::Model {
    posts::ActiveModel {
        author_id: Set(author.id),
        title: Set(title.into()),
        content: Set("text".into()),
        ..Default::default()
    }
    .insert(db)
    .await
    .expect("post")
}

/// A post published `days_ago` days ago (negative: in the future).
pub async fn post_at(
    db: &DatabaseConnection,
    author: &users::Model,
    title: &str,
    days_ago: i64,
) -> posts::Model {
    let mut post: posts::ActiveModel = draft(db, author, title).await.into();
    post.published_at = Set(Some((Utc::now() - Duration::days(days_ago)).fixed_offset()));
    post.update(db).await.expect("publish")
}

pub async fn tag(db: &DatabaseConnection, name: &str) -> tags::Model {
    tags::ActiveModel {
        name: Set(name.into()),
        ..Default::default()
    }
    .insert(db)
    .await
    .expect("tag")
}

pub async fn comment(
    db: &DatabaseConnection,
    post: &posts::Model,
    author: &users::Model,
    body: &str,
) -> comments::Model {
    comments::ActiveModel {
        post_id: Set(post.id),
        author_id: Set(author.id),
        body: Set(body.into()),
        ..Default::default()
    }
    .insert(db)
    .await
    .expect("comment")
}

/// Attach `tags` to `post` through the join table.
pub async fn attach(db: &DatabaseConnection, post: &posts::Model, tags: &[&tags::Model]) {
    for tag in tags {
        blog::models::_entities::post_tags::ActiveModel {
            post_id: Set(post.id),
            tag_id: Set(tag.id),
        }
        .insert(db)
        .await
        .expect("attach");
    }
}
