use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE themes ADD COLUMN footer_links jsonb;
             ALTER TABLE theme_settings ADD COLUMN footer_links jsonb,
                 ADD COLUMN footer_links_version integer;",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "ALTER TABLE theme_settings DROP COLUMN footer_links, DROP COLUMN footer_links_version;
             ALTER TABLE themes DROP COLUMN footer_links;",
        ).await?;
        Ok(())
    }
}
