use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for sql in [
            "ALTER TABLE tags ADD COLUMN link_slug text",
            "CREATE TABLE tag_links (
                 slug text PRIMARY KEY,
                 tag_id uuid NOT NULL REFERENCES tags(id) ON DELETE CASCADE
             )",
            "CREATE INDEX tag_links_tag_id_idx ON tag_links(tag_id)",
            "CREATE INDEX tags_name_id_idx ON tags(name, id)",
            "INSERT INTO tag_links(slug,tag_id) SELECT slug,id FROM tags",
            "CREATE FUNCTION register_tag_slug() RETURNS trigger LANGUAGE plpgsql AS $$
             BEGIN
                 INSERT INTO tag_links(slug,tag_id) VALUES(NEW.slug,NEW.id);
                 RETURN NEW;
             END $$",
            "CREATE TRIGGER register_tag_slug AFTER INSERT ON tags
                 FOR EACH ROW EXECUTE FUNCTION register_tag_slug()",
        ] {
            manager.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        for sql in [
            "DROP TRIGGER register_tag_slug ON tags",
            "DROP FUNCTION register_tag_slug()",
            "DROP TABLE tag_links",
            "DROP INDEX tags_name_id_idx",
            "ALTER TABLE tags DROP COLUMN link_slug",
        ] {
            manager.get_connection().execute_unprepared(sql).await?;
        }
        Ok(())
    }
}
