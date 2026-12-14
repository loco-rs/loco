use loco_rs::schema::*;
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, m: &SchemaManager) -> Result<(), DbErr> {
        create_table(
            m,
            "posts",
            &[
                ("id", ColType::PkAuto),
                ("title", ColType::String),
                ("slug", ColType::StringUniq),
                ("body", ColType::Text),
                ("published_at", ColType::TimestampWithTimeZoneNull),
                ("comments_count", ColType::BigInteger),
            ],
            &[("users", "author_id")],
        )
        .await
    }

    async fn down(&self, m: &SchemaManager) -> Result<(), DbErr> {
        drop_table(m, "posts").await
    }
}
