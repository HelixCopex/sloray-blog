//! Expand：页脚社交图标。只加可空列，旧二进制可继续读写原列。
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE themes ADD COLUMN social_links jsonb;
                 ALTER TABLE theme_settings ADD COLUMN social_links jsonb,
                     ADD COLUMN social_links_version integer;",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE theme_settings DROP COLUMN social_links, DROP COLUMN social_links_version;
                 ALTER TABLE themes DROP COLUMN social_links;",
            )
            .await?;
        Ok(())
    }
}
