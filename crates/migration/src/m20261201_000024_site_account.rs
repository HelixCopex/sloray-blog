//! Keep historical users for attribution, with one durable owner for authentication.
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "CREATE TABLE site_account (
                singleton boolean PRIMARY KEY DEFAULT true CHECK(singleton),
                user_id uuid NOT NULL UNIQUE REFERENCES users(id),
                avatar_source text NOT NULL DEFAULT 'auto'
                    CHECK(avatar_source IN ('auto','initials','github','cravatar','qq')),
                avatar_identifier text NOT NULL DEFAULT '',
                avatar_webp bytea
             );
             INSERT INTO site_account(user_id)
               SELECT id FROM users WHERE role='admin' ORDER BY created_at,id LIMIT 1;
             CREATE FUNCTION sloray_claim_site_account() RETURNS trigger LANGUAGE plpgsql AS $$
               BEGIN
                 INSERT INTO site_account(user_id) VALUES(NEW.id) ON CONFLICT(singleton) DO NOTHING;
                 RETURN NEW;
               END $$;
             CREATE TRIGGER claim_site_account AFTER INSERT ON users
               FOR EACH ROW WHEN (NEW.role='admin') EXECUTE FUNCTION sloray_claim_site_account();
             CREATE FUNCTION sloray_resume_owner_avatars() RETURNS trigger LANGUAGE plpgsql AS $$
               BEGIN
                 INSERT INTO outbox(id,topic,payload)
                   SELECT gen_random_uuid(),'comment.avatar',jsonb_build_object('id',c.id)
                   FROM comments c WHERE c.user_id=NEW.user_id AND c.site_role IS NOT NULL
                   AND c.status='approved' AND c.avatar_bytes IS NULL AND c.cravatar_hash IS NOT NULL;
                 RETURN NEW;
               END $$;
             CREATE TRIGGER resume_owner_avatars AFTER UPDATE OF avatar_source ON site_account
               FOR EACH ROW WHEN (OLD.avatar_source <> 'auto' AND NEW.avatar_source='auto')
               EXECUTE FUNCTION sloray_resume_owner_avatars();",
            )
            .await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .get_connection()
            .execute_unprepared(
                "DROP TRIGGER resume_owner_avatars ON site_account;
             DROP FUNCTION sloray_resume_owner_avatars();
             DROP TRIGGER claim_site_account ON users;
             DROP FUNCTION sloray_claim_site_account();
             DROP TABLE site_account;",
            )
            .await?;
        Ok(())
    }
}
