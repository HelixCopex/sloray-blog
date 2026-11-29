ALTER TABLE comments
  ADD COLUMN thread_id uuid,
  ADD COLUMN body_format text NOT NULL DEFAULT 'plain' CHECK (body_format IN ('plain','markdown_v1')),
  ADD COLUMN github_id bigint,
  ADD COLUMN email_verified_at timestamptz,
  ADD COLUMN qq_number text,
  ADD COLUMN avatar_bytes bytea,
  ADD CONSTRAINT comments_email_proof CHECK (email_verified_at IS NULL OR (github_id IS NOT NULL AND guest_email_hash IS NOT NULL));

WITH RECURSIVE tree AS (
  SELECT id, id AS root, status = 'approved' AS visible FROM comments WHERE parent_id IS NULL
  UNION ALL
  SELECT c.id, t.root, t.visible AND c.status = 'approved'
    FROM comments c JOIN tree t ON c.parent_id = t.id
)
UPDATE comments c SET thread_id = t.root,
  status = CASE WHEN c.status='approved' AND NOT t.visible THEN 'pending' ELSE c.status END
FROM tree t WHERE c.id=t.id;

ALTER TABLE comments ALTER COLUMN thread_id SET NOT NULL;
CREATE INDEX comment_thread_page ON comments(post_id, thread_id, created_at, id) WHERE status='approved';
CREATE TABLE comment_quotes (
  comment_id uuid NOT NULL REFERENCES comments(id) ON DELETE CASCADE,
  target_id uuid NOT NULL REFERENCES comments(id) ON DELETE CASCADE,
  position smallint NOT NULL,
  PRIMARY KEY(comment_id, target_id),
  UNIQUE(comment_id, position)
);
INSERT INTO comment_quotes SELECT id,parent_id,0 FROM comments WHERE parent_id IS NOT NULL;

-- Old binaries can continue to insert during an upgrade or rollback.
CREATE FUNCTION sloray_comment_set_thread() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.thread_id IS NULL THEN
    NEW.thread_id := coalesce((SELECT thread_id FROM comments WHERE id=NEW.parent_id), NEW.id);
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER comment_set_thread BEFORE INSERT ON comments FOR EACH ROW EXECUTE FUNCTION sloray_comment_set_thread();
CREATE FUNCTION sloray_comment_quote_old_parent() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.parent_id IS NOT NULL THEN
    INSERT INTO comment_quotes VALUES(NEW.id,NEW.parent_id,0);
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER comment_quote_old_parent AFTER INSERT ON comments FOR EACH ROW EXECUTE FUNCTION sloray_comment_quote_old_parent();

CREATE TABLE comment_oauth_flows (
  state_hash bytea PRIMARY KEY, return_to text NOT NULL, expires_at timestamptz NOT NULL
);
CREATE TABLE comment_readers (
  session_hash bytea PRIMARY KEY, github_id bigint NOT NULL, login text NOT NULL,
  emails jsonb NOT NULL, verified_at timestamptz NOT NULL DEFAULT now(), expires_at timestamptz NOT NULL
);
CREATE TABLE comment_challenges (
  id uuid PRIMARY KEY, nonce uuid NOT NULL, prefix text NOT NULL, subject bytea NOT NULL, origin text NOT NULL,
  difficulty smallint NOT NULL, min_age_ms bigint NOT NULL, consumed_at timestamptz,
  score double precision, device bytea, issued_at timestamptz NOT NULL DEFAULT now(), expires_at timestamptz NOT NULL
);
CREATE TABLE comment_tickets (
  digest bytea PRIMARY KEY, subject bytea NOT NULL, origin text NOT NULL, expires_at timestamptz NOT NULL
);
CREATE INDEX comment_flow_expiry ON comment_oauth_flows(expires_at);
CREATE INDEX comment_reader_expiry ON comment_readers(expires_at);
CREATE INDEX comment_challenge_subject ON comment_challenges(subject,origin,expires_at);
CREATE INDEX comment_challenge_device ON comment_challenges(device,consumed_at) WHERE device IS NOT NULL;
CREATE INDEX comment_challenge_expiry ON comment_challenges(expires_at);
CREATE INDEX comment_ticket_expiry ON comment_tickets(expires_at);
CREATE FUNCTION sloray_comment_avatar_job() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status='approved' AND OLD.status<>'approved' AND NEW.avatar_bytes IS NULL
     AND (NEW.guest_email_hash IS NOT NULL OR NEW.github_id IS NOT NULL) THEN
    INSERT INTO outbox(id,topic,payload) VALUES(gen_random_uuid(),'comment.avatar',jsonb_build_object('id',NEW.id));
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER comment_avatar_job AFTER UPDATE OF status ON comments FOR EACH ROW EXECUTE FUNCTION sloray_comment_avatar_job();
