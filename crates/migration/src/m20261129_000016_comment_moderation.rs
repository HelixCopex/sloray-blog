use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "CREATE TABLE comment_moderation_policy (
                id smallint PRIMARY KEY CHECK(id=1), version integer NOT NULL DEFAULT 1,
                enabled boolean NOT NULL DEFAULT false, allow_readers boolean NOT NULL DEFAULT true,
                allow_guests boolean NOT NULL DEFAULT false,
                max_chars integer NOT NULL DEFAULT 500 CHECK(max_chars BETWEEN 1 AND 4000),
                max_urls integer NOT NULL DEFAULT 0 CHECK(max_urls BETWEEN 0 AND 100),
                max_quotes integer NOT NULL DEFAULT 3 CHECK(max_quotes BETWEEN 0 AND 50),
                hold_terms text[] NOT NULL DEFAULT '{}'
             );
             INSERT INTO comment_moderation_policy(id) VALUES(1);
             ALTER TABLE comments ADD COLUMN submission_reason text, ADD COLUMN policy_version integer;"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "ALTER TABLE comments DROP COLUMN submission_reason, DROP COLUMN policy_version;
             DROP TABLE comment_moderation_policy",
            )
            .await?;
        Ok(())
    }
}
