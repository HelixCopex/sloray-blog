CREATE VIEW render_published_posts AS
    SELECT s.* FROM render_post_snapshots s
    JOIN render_heads h ON h.render_key=s.render_key AND h.kind='post'
    JOIN posts live ON live.id=h.document_id
    WHERE h.renderer_version=(SELECT active_version FROM render_control)
      AND s.status='published' AND s.published_at<=now()
      AND live.status='published' AND live.deleted_at IS NULL AND live.published_at<=now();

CREATE VIEW render_public_posts AS
    SELECT p.*,NULL::uuid AS render_key FROM render_post_source p
    WHERE (SELECT active_version FROM render_control) IS NULL
      AND p.status='published' AND p.deleted_at IS NULL AND p.published_at<=now()
    UNION ALL SELECT * FROM render_published_posts;

CREATE VIEW render_published_pages AS
    SELECT s.* FROM render_page_snapshots s
    JOIN render_heads h ON h.render_key=s.render_key AND h.kind='page'
    JOIN pages live ON live.id=h.document_id
    WHERE h.renderer_version=(SELECT active_version FROM render_control)
      AND s.status='published' AND live.status='published' AND live.deleted_at IS NULL;

CREATE VIEW render_public_pages AS
    SELECT p.*,NULL::uuid AS render_key FROM render_page_source p
    WHERE (SELECT active_version FROM render_control) IS NULL
      AND p.status='published' AND p.deleted_at IS NULL
    UNION ALL SELECT * FROM render_published_pages;

CREATE VIEW render_public_comments AS
    SELECT c.id,c.post_id,c.parent_id,c.user_id,c.guest_name,c.guest_email_hash,c.status,c.ip_hash,
           c.created_at,c.thread_id,c.github_id,c.email_verified_at,c.qq_number,c.avatar_bytes,
           c.site_role,c.cravatar_hash,c.submission_reason,c.policy_version,c.personal_website_url,
           CASE WHEN mode.active_version IS NULL THEN c.body_md ELSE a.comment_body END AS body_md,
           CASE WHEN mode.active_version IS NULL THEN c.body_format ELSE a.comment_format END AS body_format,
           h.render_key
    FROM comments c
    JOIN render_public_posts p ON p.id=c.post_id
    CROSS JOIN render_control mode
    LEFT JOIN render_heads h ON h.kind='comment' AND h.document_id=c.id AND h.renderer_version=mode.active_version
    LEFT JOIN render_artifacts a ON a.render_key=h.render_key
    WHERE c.status='approved' AND (mode.active_version IS NULL OR a.comment_approved);

-- Keep the original view used by tag discovery available to old API instances too.
CREATE VIEW render_source_tags AS
    SELECT pt.post_id,pt.tag_id,p.published_at,p.title FROM post_tags pt JOIN posts p ON p.id=pt.post_id
    WHERE p.status='published' AND p.deleted_at IS NULL AND p.published_at<=now();
CREATE VIEW render_published_tags AS
    SELECT s.id AS post_id,pt.tag_id,s.published_at,s.title FROM render_snapshot_tags pt
    JOIN render_published_posts s ON s.render_key=pt.render_key;
CREATE OR REPLACE VIEW public_post_tags AS
    SELECT * FROM render_source_tags WHERE (SELECT active_version FROM render_control) IS NULL
    UNION ALL SELECT * FROM render_published_tags;
