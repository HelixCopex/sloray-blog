ALTER TABLE pages ADD COLUMN design jsonb NOT NULL DEFAULT
    '{"width":"reading","header":"plain","blocks":[{"kind":"body"}]}';

-- Keep a valid legacy choice for a rolling deployment or binary rollback.
ALTER TABLE pages ADD COLUMN display_dock_icon text CHECK (display_dock_icon IN (
    'info','link','groups','language','mail','folder','star','code','calendar','explore','school','work'
));

UPDATE pages SET display_dock_icon='info'
    WHERE slug='about' AND dock_icon='article' AND deleted_at IS NULL;

-- When an older binary changes its icon, honor that choice. Saving its original
-- fallback leaves the more specific icon available to the new reader.
CREATE FUNCTION sloray_page_legacy_icon() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.display_dock_icon := NULL;
    RETURN NEW;
END $$;
CREATE TRIGGER pages_legacy_icon_trigger BEFORE UPDATE OF dock_icon ON pages FOR EACH ROW
    WHEN (OLD.dock_icon IS DISTINCT FROM NEW.dock_icon
        AND OLD.display_dock_icon IS NOT DISTINCT FROM NEW.display_dock_icon)
    EXECUTE FUNCTION sloray_page_legacy_icon();

CREATE TABLE page_revisions (
    page_id uuid NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    saved_version integer NOT NULL,
    snapshot jsonb NOT NULL,
    PRIMARY KEY(page_id,saved_version)
);
CREATE FUNCTION sloray_record_page_revision() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    INSERT INTO page_revisions(page_id,saved_version,snapshot) VALUES (
        OLD.id, OLD.version, jsonb_build_object(
            'id',OLD.id,'slug',OLD.slug,'title',OLD.title,'summary',OLD.summary,'body_md',OLD.body_md,
            'design',OLD.design,'status',OLD.status,'show_in_nav',OLD.show_in_nav,'nav_order',OLD.nav_order,
            'dock_icon',coalesce(OLD.display_dock_icon,OLD.dock_icon),'editor_note',OLD.editor_note,'version',OLD.version,'updated_at',OLD.updated_at
        )
    );
    DELETE FROM page_revisions WHERE page_id=OLD.id AND saved_version IN (
        SELECT saved_version FROM page_revisions WHERE page_id=OLD.id ORDER BY saved_version DESC OFFSET 5
    );
    RETURN NEW;
END $$;
CREATE TRIGGER pages_revision_trigger AFTER UPDATE OF version ON pages
    FOR EACH ROW WHEN (NEW.version > OLD.version AND NEW.deleted_at IS NULL)
    EXECUTE FUNCTION sloray_record_page_revision();

-- The search excerpt, both indexers and the invalidation hash share this projection.
-- Embedded programs are searched by their visible title only.
CREATE FUNCTION sloray_page_text(body_md text, design jsonb) RETURNS text
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE AS $$
    SELECT coalesce(string_agg(
        CASE block->>'kind'
            WHEN 'body' THEN body_md
            WHEN 'markdown' THEN block->>'text'
            WHEN 'action' THEN block->>'label'
            WHEN 'embed' THEN block->>'title'
            WHEN 'links' THEN concat_ws(E'\n',block->>'title',(
                SELECT string_agg(concat_ws(' ',item->>'name',item->>'description'), E'\n' ORDER BY seq)
                FROM jsonb_array_elements(block->'items') WITH ORDINALITY AS links(item,seq)
            ))
        END, E'\n' ORDER BY ord), '')
    FROM jsonb_array_elements(design->'blocks') WITH ORDINALITY AS blocks(block,ord)
$$;

ALTER TABLE pages ADD COLUMN legacy_search_body boolean NOT NULL DEFAULT false;
CREATE FUNCTION sloray_page_search() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE cfg regconfig; mode text; content text; composed_hash text;
BEGIN
    SELECT config::regconfig,engine INTO cfg,mode FROM search_settings;
    content := sloray_page_text(NEW.body_md,NEW.design);
    NEW.legacy_search_body := false;
    IF mode='database' THEN
        NEW.search_vector := setweight(to_tsvector(cfg,NEW.title),'A')
            || setweight(to_tsvector(cfg,NEW.summary),'B') || setweight(to_tsvector(cfg,content),'C');
    ELSE
        composed_hash := md5(jsonb_build_array(NEW.title,NEW.summary,content)::text);
        IF NEW.search_source=md5(jsonb_build_array(NEW.title,NEW.summary,NEW.body_md)::text)
            AND NEW.search_source<>composed_hash AND TG_OP='UPDATE' THEN
            -- Older indexers segment body_md alone. Allow their rebuild loop to finish
            -- and tell a newer worker to replace this provisional index.
            NEW.legacy_search_body := NEW.title=OLD.title AND NEW.summary=OLD.summary
                AND NEW.body_md=OLD.body_md AND NEW.design=OLD.design;
        END IF;
        IF NEW.search_source=composed_hash OR NEW.legacy_search_body THEN
            NEW.search_vector := setweight(to_tsvector(cfg,coalesce(NEW.search_title,'')),'A')
                || setweight(to_tsvector(cfg,coalesce(NEW.search_summary,'')),'B')
                || setweight(to_tsvector(cfg,coalesce(NEW.search_body,'')),'C');
        ELSE
            NEW.search_vector := NULL;
        END IF;
    END IF;
    RETURN NEW;
END $$;
DROP TRIGGER pages_search_trigger ON pages;
CREATE TRIGGER pages_search_trigger BEFORE INSERT OR UPDATE OF title,summary,body_md,design,
    search_title,search_summary,search_body,search_source ON pages
    FOR EACH ROW EXECUTE FUNCTION sloray_page_search();

-- The slug namespace includes soft-deleted rows. ALTER TABLE above holds the table lock
-- throughout the migration so a simultaneous page insert cannot take our chosen slug.
DO $$
DECLARE candidate text := 'friends'; suffix integer := 1;
BEGIN
    WHILE EXISTS (SELECT 1 FROM pages WHERE slug=candidate) LOOP
        suffix := suffix + 1;
        candidate := 'friends-' || suffix;
    END LOOP;
    INSERT INTO pages(id,slug,title,summary,body_md,status,dock_icon,display_dock_icon,show_in_nav,nav_order,design)
    VALUES ('bb849bda-6f26-4872-9f09-6ae03402cda0',candidate,'友链',
        '从这里出发，去朋友们的网站逛逛。','','published','person','groups',true,10,
        '{"width":"wide","header":"tonal","blocks":[{"kind":"body"},{"kind":"links","title":"朋友们","items":[]},{"kind":"applications"}]}')
    ON CONFLICT (id) DO NOTHING;
END $$;
