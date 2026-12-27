//! sea-orm-migration migrations, laid out like a Loco app's `migration/` crate
//! (one file per migration: `DeriveMigrationName` takes the name from `file!()`).
use sea_orm_migration::prelude::*;

mod m20260101_000001_users;
mod m20260101_000002_posts;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20260101_000001_users::Migration),
            Box::new(m20260101_000002_posts::Migration),
        ]
    }
}
