use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "CREATE INDEX tags_name_prefix_idx ON tags USING spgist (lower(name));
             CREATE INDEX tags_link_prefix_idx ON tags USING spgist (lower(coalesce(link_slug,slug)));
             CREATE VIEW public_post_tags AS
                 SELECT pt.post_id, pt.tag_id, p.published_at, p.title FROM post_tags pt JOIN posts p ON p.id = pt.post_id
                 WHERE p.status = 'published' AND p.deleted_at IS NULL AND p.published_at <= now();
             CREATE FUNCTION tag_affinity(shared bigint, first_count bigint, second_count bigint)
             RETURNS double precision LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
                 SELECT (shared::float8 / (first_count + second_count - shared))
                      * (shared::float8 / (shared + 1))
             $$"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP FUNCTION tag_affinity(bigint,bigint,bigint);
             DROP VIEW public_post_tags;
             DROP INDEX tags_link_prefix_idx;
             DROP INDEX tags_name_prefix_idx",
            )
            .await?;
        Ok(())
    }
}
