CREATE OR REPLACE VIEW public_post_tags AS
    SELECT pt.post_id,pt.tag_id,p.published_at,p.title FROM post_tags pt JOIN posts p ON p.id=pt.post_id
    WHERE p.status='published' AND p.deleted_at IS NULL AND p.published_at<=now();
DROP VIEW render_public_comments,render_public_pages,render_public_posts;
DROP VIEW render_source_tags,render_published_tags;
DROP VIEW render_published_posts,render_published_pages;
DROP TRIGGER render_post_tag_change ON post_tags;
DROP TRIGGER render_comment_change ON comments;
DROP TRIGGER render_page_change ON pages;
DROP TRIGGER render_post_change ON posts;
DROP FUNCTION render_tags_changed(),render_source_changed(),render_enqueue(text,uuid,integer);
DROP FUNCTION render_publish(text,uuid,uuid,uuid,text,jsonb,uuid[]);
DROP FUNCTION render_prepare(text),render_backfill(text,integer),render_activate(text),render_disable();
DROP FUNCTION render_covered(text),render_source(text,uuid);
DROP VIEW render_inventory,render_page_source,render_post_source;
DROP TABLE render_snapshot_tags,render_page_snapshots,render_post_snapshots,render_heads;
DROP TABLE render_artifacts,render_jobs,render_control;
