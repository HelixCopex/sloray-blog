use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        // Defaults also cover articles inserted by an older binary during rollback.
        manager.get_connection().execute_unprepared(
            "ALTER TABLE posts
             ADD COLUMN source_kind text NOT NULL DEFAULT 'original'
                 CHECK (source_kind IN ('original','reprint','translation')),
             ADD COLUMN source_author text,
             ADD COLUMN source_title text,
             ADD COLUMN source_url text,
             ADD COLUMN license_code text NOT NULL DEFAULT 'by-nc-sa'
                 CHECK (license_code IN ('by','by-sa','by-nd','by-nc','by-nc-sa','by-nc-nd','unspecified')),
             ADD COLUMN license_version text DEFAULT '4.0',
             ADD CONSTRAINT posts_license_version CHECK (
                 (license_code = 'unspecified' AND license_version IS NULL) OR
                 (license_code <> 'unspecified' AND license_version IS NOT NULL AND license_version IN ('1.0','2.0','2.5','3.0','4.0'))),
             ADD CONSTRAINT posts_source_credit CHECK (
                 (source_kind = 'original' AND source_author IS NULL AND source_title IS NULL AND source_url IS NULL) OR
                 (source_kind <> 'original' AND source_author IS NOT NULL AND source_url IS NOT NULL))"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE posts
             DROP CONSTRAINT posts_source_credit, DROP CONSTRAINT posts_license_version,
             DROP COLUMN source_kind, DROP COLUMN source_author, DROP COLUMN source_title,
             DROP COLUMN source_url, DROP COLUMN license_code, DROP COLUMN license_version",
            )
            .await?;
        Ok(())
    }
}
