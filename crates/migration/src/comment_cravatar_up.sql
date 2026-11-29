ALTER TABLE comments ADD COLUMN cravatar_hash bytea CHECK (octet_length(cravatar_hash) = 16);

-- Recover only addresses that still match the original SHA-256 snapshot.
WITH addresses AS (
    SELECT id, qq_number || '@qq.com' AS email
    FROM comments WHERE qq_number ~ '^[0-9]{1,20}$'
    UNION ALL
    SELECT c.id, lower(trim(u.email))
    FROM comments c JOIN users u ON u.id = c.user_id WHERE c.site_role IS NOT NULL
    UNION ALL
    SELECT c.id, lower(trim(mail->>'email'))
    FROM comments c JOIN comment_readers r ON r.github_id = c.github_id
    CROSS JOIN LATERAL jsonb_array_elements(r.emails) AS mail
    WHERE r.expires_at > now() AND c.email_verified_at IS NOT NULL
), recovered AS (
    UPDATE comments c SET cravatar_hash = decode(md5(a.email), 'hex')
    FROM addresses a
    WHERE c.id = a.id AND c.guest_email_hash = sha256(convert_to(a.email, 'UTF8'))
    RETURNING c.id, c.status, c.avatar_bytes IS NULL AS missing
)
INSERT INTO outbox(id, topic, payload)
SELECT gen_random_uuid(), 'comment.avatar', jsonb_build_object('id', c.id)
FROM recovered c
WHERE c.status = 'approved' AND c.missing AND NOT EXISTS (
    SELECT 1 FROM outbox o WHERE o.topic = 'comment.avatar'
      AND o.processed_at IS NULL AND o.payload->>'id' = c.id::text
);
