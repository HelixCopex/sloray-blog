//! Forward-only data cleanup: retain five snapshots per post without changing schema.
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "WITH ranked AS (SELECT id,row_number() OVER (PARTITION BY post_id ORDER BY created_at DESC,id DESC) AS position FROM post_revisions) DELETE FROM post_revisions USING ranked WHERE post_revisions.id=ranked.id AND ranked.position>5"
        ).await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        // Pruned snapshots cannot be reconstructed; binary rollback keeps the schema.
        Ok(())
    }
}
