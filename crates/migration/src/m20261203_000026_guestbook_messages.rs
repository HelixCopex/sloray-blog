use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "CREATE TABLE guestbook_messages (
                    id uuid PRIMARY KEY,
                    user_id uuid REFERENCES users(id) ON DELETE SET NULL,
                    site_role text,
                    author_name text NOT NULL,
                    email_hash bytea,
                    github_id bigint,
                    email_verified_at timestamptz,
                    personal_website_url text,
                    body text NOT NULL,
                    status text NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'approved', 'spam')),
                    submission_reason text,
                    policy_version integer,
                    ip_hash bytea,
                    created_at timestamptz NOT NULL DEFAULT now()
                );
                CREATE INDEX guestbook_messages_public_idx
                    ON guestbook_messages (created_at DESC, id DESC)
                    WHERE status = 'approved';
                CREATE INDEX guestbook_messages_queue_idx
                    ON guestbook_messages (status, created_at DESC, id DESC);",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("DROP TABLE guestbook_messages")
            .await?;
        Ok(())
    }
}
