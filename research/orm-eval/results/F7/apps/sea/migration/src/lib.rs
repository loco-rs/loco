#![allow(elided_lifetimes_in_paths)]
#![allow(clippy::wildcard_imports)]
pub use sea_orm_migration::prelude::*;
mod m20220101_000001_users;

mod m20261214_082927_tags;
mod m20261214_083102_posts;
mod m20261214_083255_comments;
mod m20261214_083418_create_join_table_posts_and_tags;
mod m20261214_083433_rename_body_to_content_on_posts;
pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20220101_000001_users::Migration),
            Box::new(m20261214_082927_tags::Migration),
            Box::new(m20261214_083102_posts::Migration),
            Box::new(m20261214_083255_comments::Migration),
            Box::new(m20261214_083418_create_join_table_posts_and_tags::Migration),
            Box::new(m20261214_083433_rename_body_to_content_on_posts::Migration),
            // inject-above (do not remove this comment)
        ]
    }
}
