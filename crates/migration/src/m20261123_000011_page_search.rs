//! Expand: give independent pages the same rebuildable search fields as posts.
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        for sql in [
            "ALTER TABLE pages ADD COLUMN search_title text, ADD COLUMN search_summary text, ADD COLUMN search_body text, ADD COLUMN search_source text, ADD COLUMN search_vector tsvector",
            // The existing trigger function operates on NEW's search fields, independent of its table.
            "CREATE TRIGGER pages_search_trigger BEFORE INSERT OR UPDATE OF title,summary,body_md,search_title,search_summary,search_body,search_source ON pages FOR EACH ROW EXECUTE FUNCTION sloray_posts_search()",
            "UPDATE pages SET title=title WHERE deleted_at IS NULL AND (SELECT engine='database' FROM search_settings)",
            "CREATE INDEX pages_search_idx ON pages USING GIN(search_vector) WHERE deleted_at IS NULL AND status='published'",
        ] {
            db.execute_unprepared(sql).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let db = manager.get_connection();
        for sql in [
            "DROP TRIGGER pages_search_trigger ON pages",
            "DROP INDEX pages_search_idx",
            "ALTER TABLE pages DROP COLUMN search_title,DROP COLUMN search_summary,DROP COLUMN search_body,DROP COLUMN search_source,DROP COLUMN search_vector",
        ] {
            db.execute_unprepared(sql).await?;
        }
        Ok(())
    }
}
