//! Entities and DDL/seed for the broader ops (c1-c11), compact-format like `cargo loco db entities`.
//! The Related impls for posts live here (orphan rule) so `LoaderTrait::load_many` / `load_many_to_many` work.
use crate::models::_entities::{posts, users};
use sea_orm::entity::prelude::*;

pub mod comments {
    use super::*;
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "comments")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub post_id: i64,
        pub body: String,
        pub created_at: DateTimeWithTimeZone,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(belongs_to = "super::posts::Entity", from = "Column::PostId", to = "super::posts::Column::Id")]
        Posts,
    }
    impl Related<super::posts::Entity> for Entity {
        fn to() -> RelationDef {
            Relation::Posts.def()
        }
    }
    impl ActiveModelBehavior for ActiveModel {}
}
pub mod tags {
    use super::*;
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "tags")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub name: String,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}
pub mod taggings {
    use super::*;
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "taggings")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub post_id: i64,
        pub tag_id: i64,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {
        #[sea_orm(belongs_to = "super::posts::Entity", from = "Column::PostId", to = "super::posts::Column::Id")]
        Posts,
        #[sea_orm(belongs_to = "super::tags::Entity", from = "Column::TagId", to = "super::tags::Column::Id")]
        Tags,
    }
    impl ActiveModelBehavior for ActiveModel {}
}
pub mod images {
    use super::*;
    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "images")]
    pub struct Model {
        #[sea_orm(primary_key)]
        pub id: i64,
        pub url: String,
        pub imageable_type: String,
        pub imageable_id: i64,
    }
    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}
    impl ActiveModelBehavior for ActiveModel {}
}

impl Related<comments::Entity> for posts::Entity {
    fn to() -> RelationDef {
        comments::Relation::Posts.def().rev()
    }
}
impl Related<tags::Entity> for posts::Entity {
    fn to() -> RelationDef {
        taggings::Relation::Tags.def()
    }
    fn via() -> Option<RelationDef> {
        Some(taggings::Relation::Posts.def().rev())
    }
}
#[allow(dead_code)]
fn _users_marker(_: users::Model) {}

pub const SQLITE_DDL: [&str; 6] = [
    "CREATE TABLE comments (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), body TEXT NOT NULL, created_at DATETIME NOT NULL)",
    "CREATE TABLE tags (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE taggings (id INTEGER PRIMARY KEY AUTOINCREMENT, post_id INTEGER NOT NULL REFERENCES posts(id), tag_id INTEGER NOT NULL REFERENCES tags(id))",
    "CREATE TABLE images (id INTEGER PRIMARY KEY AUTOINCREMENT, url TEXT NOT NULL, imageable_type TEXT NOT NULL, imageable_id INTEGER NOT NULL)",
    "CREATE INDEX images_imageable ON images(imageable_type, imageable_id)",
    "CREATE INDEX comments_post_id ON comments(post_id)",
];
pub const PG_DDL: [&str; 6] = [
    "CREATE TABLE comments (id BIGSERIAL PRIMARY KEY, post_id BIGINT NOT NULL REFERENCES posts(id), body TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL)",
    "CREATE TABLE tags (id BIGSERIAL PRIMARY KEY, name TEXT NOT NULL)",
    "CREATE TABLE taggings (id BIGSERIAL PRIMARY KEY, post_id BIGINT NOT NULL REFERENCES posts(id), tag_id BIGINT NOT NULL REFERENCES tags(id))",
    "CREATE TABLE images (id BIGSERIAL PRIMARY KEY, url TEXT NOT NULL, imageable_type TEXT NOT NULL, imageable_id BIGINT NOT NULL)",
    "CREATE INDEX images_imageable ON images(imageable_type, imageable_id)",
    "CREATE INDEX comments_post_id ON comments(post_id)",
];
pub const INDEXES: [&str; 2] = [
    "CREATE INDEX taggings_post_id ON taggings(post_id)",
    "CREATE INDEX taggings_tag_id ON taggings(tag_id)",
];
pub const EXTRA_SEED: [&str; 5] = [
    "INSERT INTO comments (post_id, body, created_at) SELECT p.id, 'comment', '2024-01-01 00:00:00' FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2 UNION ALL SELECT 3) k WHERE p.id <= 1000",
    "INSERT INTO tags (name) VALUES ('t1'),('t2'),('t3'),('t4'),('t5'),('t6'),('t7'),('t8'),('t9'),('t10'),('t11'),('t12'),('t13'),('t14'),('t15'),('t16'),('t17'),('t18'),('t19'),('t20')",
    "INSERT INTO taggings (post_id, tag_id) SELECT p.id, ((p.id * 2 + k.n) % 20) + 1 FROM posts p, (SELECT 1 AS n UNION ALL SELECT 2) k WHERE p.id <= 1000",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'u.png', 'User', id FROM users WHERE id <= 50",
    "INSERT INTO images (url, imageable_type, imageable_id) SELECT 'p.png', 'Post', id FROM posts WHERE id <= 50",
];
