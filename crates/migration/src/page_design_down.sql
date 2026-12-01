DROP TRIGGER pages_revision_trigger ON pages;
DROP FUNCTION sloray_record_page_revision();
DROP TABLE page_revisions;

DROP TRIGGER pages_search_trigger ON pages;
DROP FUNCTION sloray_page_search();
DROP FUNCTION sloray_page_text(text,jsonb);
CREATE TRIGGER pages_search_trigger BEFORE INSERT OR UPDATE OF title,summary,body_md,
    search_title,search_summary,search_body,search_source ON pages
    FOR EACH ROW EXECUTE FUNCTION sloray_posts_search();

-- Leave manually edited pages in place when reverting this migration.
DELETE FROM pages WHERE id='bb849bda-6f26-4872-9f09-6ae03402cda0' AND version=1;
DROP TRIGGER pages_legacy_icon_trigger ON pages;
DROP FUNCTION sloray_page_legacy_icon();
ALTER TABLE pages DROP COLUMN display_dock_icon;

UPDATE pages SET search_source=NULL, title=title
    WHERE design->'blocks' <> '[{"kind":"body"}]' AND deleted_at IS NULL;
ALTER TABLE pages DROP COLUMN design, DROP COLUMN legacy_search_body;
