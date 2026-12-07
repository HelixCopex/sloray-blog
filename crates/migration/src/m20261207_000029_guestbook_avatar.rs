//! Guestbook avatars, reusing the comment provider pipeline.
//!
//! Additive only: older binaries ignore the new nullable columns and the new
//! outbox topic, so a binary rollback still reads and writes guestbook rows.
//!
//! Existing rows are recovered only when the evidence is still present:
//! * a site account role plus the account's email, or
//! * a GitHub reader whose unexpired session still holds the verified email.
//!
//! In both cases the recovered address must hash to the stored SHA-256. A
//! historical guest who left only `email_hash` cannot be recovered, because a
//! Cravatar hash needs the address itself and names/IPs are not evidence. Those
//! rows keep the initials fallback.
use sea_orm_migration::prelude::*;

#[derive(DeriveMigrationName)]
pub struct Migration;

const UP: &str = r#"
ALTER TABLE guestbook_messages
  ADD COLUMN cravatar_hash bytea CHECK (octet_length(cravatar_hash) = 16),
  ADD COLUMN qq_number text,
  ADD COLUMN avatar_bytes bytea;

-- Recover only addresses that still match the original SHA-256 snapshot.
WITH addresses AS (
    SELECT g.id, lower(btrim(u.email)) AS email
    FROM guestbook_messages g JOIN users u ON u.id = g.user_id
    WHERE g.site_role IS NOT NULL AND g.email_hash IS NOT NULL
    UNION ALL
    SELECT g.id, lower(btrim(mail->>'email'))
    FROM guestbook_messages g JOIN comment_readers r ON r.github_id = g.github_id
    CROSS JOIN LATERAL jsonb_array_elements(r.emails) AS mail
    WHERE r.expires_at > now() AND g.email_verified_at IS NOT NULL
      AND g.email_hash IS NOT NULL
)
UPDATE guestbook_messages g SET cravatar_hash = decode(md5(a.email), 'hex'),
    qq_number = CASE WHEN a.email ~ '^[0-9]{1,20}@qq\.com$' THEN split_part(a.email, '@', 1) END
FROM addresses a
WHERE g.id = a.id AND g.cravatar_hash IS NULL
  AND g.email_hash = sha256(convert_to(a.email, 'UTF8'));

-- Historical comments already carry the derived provider identifiers for some
-- of the same mailboxes. Match only their normalized email digests.
UPDATE guestbook_messages g SET cravatar_hash = c.cravatar_hash, qq_number = c.qq_number
FROM comments c WHERE g.cravatar_hash IS NULL AND g.email_hash = c.guest_email_hash
  AND c.cravatar_hash IS NOT NULL;

-- A separate statement: the INSERT below must see the hashes the UPDATE just
-- wrote. A data-modifying CTE and its outer statement share one snapshot, so
-- enqueuing inside the same statement would miss every recovered row.
INSERT INTO outbox(id, topic, payload)
SELECT gen_random_uuid(), 'guestbook.avatar', jsonb_build_object('id', g.id)
FROM guestbook_messages g
WHERE g.status = 'approved' AND g.avatar_bytes IS NULL
  AND (g.github_id IS NOT NULL OR g.cravatar_hash IS NOT NULL)
  AND NOT EXISTS (
      SELECT 1 FROM site_account a
      WHERE a.user_id = g.user_id AND g.site_role IS NOT NULL
        AND a.avatar_source <> 'auto'
  )
  AND NOT EXISTS (
      SELECT 1 FROM outbox o WHERE o.topic = 'guestbook.avatar'
        AND o.processed_at IS NULL AND o.payload->>'id' = g.id::text
  );

CREATE FUNCTION sloray_guestbook_avatar_job() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status = 'approved'
     AND (TG_OP = 'INSERT' OR OLD.status <> 'approved')
     AND NEW.avatar_bytes IS NULL
     AND (NEW.github_id IS NOT NULL OR NEW.cravatar_hash IS NOT NULL)
     AND NOT EXISTS (
         SELECT 1 FROM site_account a
         WHERE a.user_id = NEW.user_id AND NEW.site_role IS NOT NULL
           AND a.avatar_source <> 'auto'
     ) THEN
    INSERT INTO outbox(id, topic, payload)
      VALUES(gen_random_uuid(), 'guestbook.avatar', jsonb_build_object('id', NEW.id));
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER guestbook_avatar_job AFTER INSERT OR UPDATE ON guestbook_messages
  FOR EACH ROW EXECUTE FUNCTION sloray_guestbook_avatar_job();

-- Returning to the automatic provider must resume rows whose owner-picked
-- image was serving in place of the provider bytes.
CREATE FUNCTION sloray_resume_owner_guestbook_avatars() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO outbox(id, topic, payload)
  SELECT gen_random_uuid(), 'guestbook.avatar', jsonb_build_object('id', g.id)
  FROM guestbook_messages g
  WHERE g.user_id = NEW.user_id AND g.site_role IS NOT NULL
    AND g.status = 'approved' AND g.avatar_bytes IS NULL
    AND g.cravatar_hash IS NOT NULL
    AND NOT EXISTS (
        SELECT 1 FROM outbox o WHERE o.topic = 'guestbook.avatar'
          AND o.processed_at IS NULL AND o.payload->>'id' = g.id::text
    );
  RETURN NEW;
END $$;
CREATE TRIGGER resume_owner_guestbook_avatars
  AFTER UPDATE OF avatar_source ON site_account
  FOR EACH ROW WHEN (OLD.avatar_source <> 'auto' AND NEW.avatar_source = 'auto')
  EXECUTE FUNCTION sloray_resume_owner_guestbook_avatars();
"#;

const DOWN: &str = r#"
DROP TRIGGER IF EXISTS resume_owner_guestbook_avatars ON site_account;
DROP FUNCTION IF EXISTS sloray_resume_owner_guestbook_avatars();
DROP TRIGGER IF EXISTS guestbook_avatar_job ON guestbook_messages;
DROP FUNCTION IF EXISTS sloray_guestbook_avatar_job();
DELETE FROM outbox WHERE topic = 'guestbook.avatar';
ALTER TABLE guestbook_messages
  DROP COLUMN IF EXISTS avatar_bytes,
  DROP COLUMN IF EXISTS qq_number,
  DROP COLUMN IF EXISTS cravatar_hash;
"#;

#[async_trait::async_trait]
impl MigrationTrait for Migration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(UP).await?;
        Ok(())
    }

    async fn down(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager.get_connection().execute_unprepared(DOWN).await?;
        Ok(())
    }
}
