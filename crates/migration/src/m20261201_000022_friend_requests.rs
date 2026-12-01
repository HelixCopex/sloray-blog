use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(
            "CREATE TABLE friend_requests (
                id uuid PRIMARY KEY,
                page_id uuid NOT NULL REFERENCES pages(id),
                name text NOT NULL, url text NOT NULL, description text NOT NULL,
                avatar_url text,
                status text NOT NULL DEFAULT 'pending' CHECK(status IN ('pending','approved','rejected')),
                created_at timestamptz NOT NULL DEFAULT now(),
                reviewed_at timestamptz,
                reviewed_by uuid REFERENCES users(id) ON DELETE SET NULL
             );
             CREATE UNIQUE INDEX friend_requests_pending_url ON friend_requests(page_id,url) WHERE status='pending';
             CREATE INDEX friend_requests_queue ON friend_requests(status,id DESC)"
        ).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared("DROP TABLE friend_requests")
            .await?;
        Ok(())
    }
}
