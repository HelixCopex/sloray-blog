//! Expand：成品清单；旧媒体保留原来的 URL 和元数据。
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for sql in [
            "ALTER TABLE media ADD COLUMN renditions jsonb, ADD COLUMN photo_info jsonb",
            "CREATE INDEX media_library_idx ON media(created_at DESC,id DESC) WHERE deleted_at IS NULL",
            "CREATE TABLE media_upload_manifests (
                id uuid PRIMARY KEY,
                media_id uuid NOT NULL UNIQUE,
                owner_id uuid REFERENCES users(id) ON DELETE SET NULL,
                bucket text NOT NULL,
                manifest jsonb NOT NULL,
                expires_at timestamptz NOT NULL,
                completed_at timestamptz,
                cancelled_at timestamptz
            )",
            "CREATE INDEX media_upload_manifests_expiry_idx ON media_upload_manifests(expires_at) WHERE completed_at IS NULL",
        ] {
            manager.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for sql in [
            "DROP TABLE media_upload_manifests",
            "DROP INDEX media_library_idx",
            "ALTER TABLE media DROP COLUMN renditions,DROP COLUMN photo_info",
        ] {
            manager.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}
