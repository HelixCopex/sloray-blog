use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE posts ADD COLUMN editor_note text;
                 ALTER TABLE pages ADD COLUMN editor_note text;
                 ALTER TABLE themes ADD COLUMN mobile_dock jsonb NOT NULL DEFAULT '{}';
                 ALTER TABLE theme_settings ADD COLUMN mobile_dock jsonb NOT NULL DEFAULT '{}';",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE theme_settings DROP COLUMN mobile_dock;
                 ALTER TABLE themes DROP COLUMN mobile_dock;
                 ALTER TABLE pages DROP COLUMN editor_note;
                 ALTER TABLE posts DROP COLUMN editor_note;",
            )
            .await?;
        Ok(())
    }
}
