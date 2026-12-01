-- Until an administrator activates a fully prepared renderer, all public reads use the source.
CREATE TABLE render_control (
    singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton),
    active_version text, candidate_version text, previous_version text
);
INSERT INTO render_control DEFAULT VALUES;

CREATE TABLE render_jobs (
    kind text NOT NULL CHECK (kind IN ('post','page','comment')),
    document_id uuid NOT NULL, renderer_version text NOT NULL,
    generation uuid NOT NULL DEFAULT gen_random_uuid(), source_version integer NOT NULL,
    available_at timestamptz NOT NULL DEFAULT now(), lease_until timestamptz, lease_token uuid,
    attempts integer NOT NULL DEFAULT 0, last_error text,
    PRIMARY KEY(kind,document_id,renderer_version)
);
CREATE INDEX render_jobs_ready ON render_jobs(renderer_version,available_at);

CREATE TABLE render_artifacts (
    render_key uuid PRIMARY KEY, kind text NOT NULL, document_id uuid NOT NULL,
    renderer_version text NOT NULL, source_version integer NOT NULL, generation uuid NOT NULL,
    manifest jsonb NOT NULL, media_ids uuid[] NOT NULL,
    comment_body text, comment_format text, comment_approved boolean
);
CREATE INDEX render_artifacts_document ON render_artifacts(kind,document_id,renderer_version);
CREATE TABLE render_heads (
    kind text NOT NULL, document_id uuid NOT NULL, renderer_version text NOT NULL,
    render_key uuid NOT NULL UNIQUE REFERENCES render_artifacts ON DELETE CASCADE,
    previous_key uuid REFERENCES render_artifacts ON DELETE SET NULL,
    public_slug text,
    PRIMARY KEY(kind,document_id,renderer_version)
);
CREATE INDEX render_heads_previous ON render_heads(previous_key) WHERE previous_key IS NOT NULL;
CREATE UNIQUE INDEX render_heads_slug ON render_heads(kind,renderer_version,public_slug)
    WHERE public_slug IS NOT NULL;

-- Only the public projection and indexed search vector are copied. Editorial notes,
-- pre-segmented source columns, visitor information and avatar bytes stay at their source.
CREATE VIEW render_post_source AS
    SELECT id,slug,title,summary,body_md,status,published_at,author_id,cover_media_id,lang,
           version,created_at,updated_at,deleted_at,source_kind,source_author,source_title,
           source_url,license_code,license_version,search_vector FROM posts;
CREATE VIEW render_page_source AS
    SELECT id,slug,title,summary,body_md,status,show_in_nav,nav_order,dock_icon,version,created_at,
           updated_at,deleted_at,display_dock_icon,design,search_vector FROM pages;
CREATE TABLE render_post_snapshots AS
    SELECT p.*, NULL::uuid AS render_key FROM render_post_source p WITH NO DATA;
ALTER TABLE render_post_snapshots ADD PRIMARY KEY(render_key),
    ADD FOREIGN KEY(render_key) REFERENCES render_artifacts ON DELETE CASCADE;
CREATE INDEX render_post_snapshots_slug ON render_post_snapshots(slug);
CREATE INDEX render_post_snapshots_listing ON render_post_snapshots(published_at DESC,id DESC);
CREATE INDEX render_post_snapshots_search ON render_post_snapshots USING gin(search_vector);
CREATE TABLE render_page_snapshots AS
    SELECT p.*, NULL::uuid AS render_key FROM render_page_source p WITH NO DATA;
ALTER TABLE render_page_snapshots ADD PRIMARY KEY(render_key),
    ADD FOREIGN KEY(render_key) REFERENCES render_artifacts ON DELETE CASCADE;
CREATE INDEX render_page_snapshots_slug ON render_page_snapshots(slug);
CREATE INDEX render_page_snapshots_navigation ON render_page_snapshots(nav_order,id);
CREATE INDEX render_page_snapshots_search ON render_page_snapshots USING gin(search_vector);
CREATE TABLE render_snapshot_tags (
    render_key uuid NOT NULL REFERENCES render_artifacts ON DELETE CASCADE,
    tag_id uuid NOT NULL, PRIMARY KEY(render_key,tag_id)
);
CREATE INDEX render_snapshot_tags_tag ON render_snapshot_tags(tag_id,render_key);

CREATE VIEW render_inventory AS
    SELECT 'post'::text AS kind,id AS document_id,version AS source_version,
           status='published' AND published_at <= now() AS required
    FROM posts WHERE deleted_at IS NULL
    UNION ALL SELECT 'page',id,version,status='published' FROM pages WHERE deleted_at IS NULL
    UNION ALL SELECT 'comment',c.id,1,c.status='approved' AND p.status='published'
        AND p.published_at<=now() FROM comments c JOIN posts p ON p.id=c.post_id
        WHERE p.deleted_at IS NULL;

-- The renderer receives only Markdown inputs, never author identities, email or moderation data.
CREATE FUNCTION render_source(k text, doc uuid) RETURNS jsonb LANGUAGE sql STABLE AS $$
    SELECT jsonb_build_object('body_md',p.body_md,'cover_media_id',p.cover_media_id)
        FROM posts p WHERE k='post' AND p.id=doc AND p.deleted_at IS NULL
    UNION ALL SELECT jsonb_build_object('body_md',p.body_md,'design',p.design)
        FROM pages p WHERE k='page' AND p.id=doc AND p.deleted_at IS NULL
    UNION ALL SELECT jsonb_build_object('body_md',c.body_md,'body_format',c.body_format)
        FROM comments c WHERE k='comment' AND c.id=doc
$$;
