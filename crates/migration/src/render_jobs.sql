-- A source write and its replacement job commit together. The generation, not just the
-- editorial version, distinguishes repeated tag edits or comment approvals at that version.
CREATE FUNCTION render_enqueue(k text, doc uuid, v integer) RETURNS void LANGUAGE plpgsql AS $$
DECLARE cfg render_control%ROWTYPE;
BEGIN
    SELECT * INTO cfg FROM render_control FOR SHARE;
    INSERT INTO render_jobs(kind,document_id,renderer_version,source_version)
        SELECT k,doc,r,v FROM (SELECT DISTINCT unnest(ARRAY[cfg.active_version,cfg.candidate_version,cfg.previous_version]) r) modes
        WHERE r IS NOT NULL
    ON CONFLICT(kind,document_id,renderer_version) DO UPDATE
       SET generation=gen_random_uuid(),source_version=excluded.source_version,available_at=now(),
           lease_token=NULL,lease_until=NULL,attempts=0,last_error=NULL;
    IF FOUND THEN PERFORM pg_notify('sloray_render',''); END IF;
END $$;

CREATE FUNCTION render_source_changed() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE k text := TG_ARGV[0]; v integer; visible boolean; was_visible boolean := false;
BEGIN
    IF TG_OP='DELETE' THEN
        DELETE FROM render_jobs WHERE kind=k AND document_id=OLD.id;
        DELETE FROM render_artifacts WHERE kind=k AND document_id=OLD.id;
        RETURN OLD;
    END IF;
    IF k='comment' THEN
        IF TG_OP='UPDATE' AND (OLD.body_md,OLD.body_format,OLD.status)
            IS NOT DISTINCT FROM (NEW.body_md,NEW.body_format,NEW.status) THEN RETURN NEW; END IF;
        visible := NEW.status='approved'; v := 1;
        IF TG_OP='UPDATE' THEN was_visible := OLD.status='approved'; END IF;
    ELSE
        v := NEW.version;
        visible := NEW.status='published' AND NEW.deleted_at IS NULL;
        IF k='post' THEN visible := visible AND NEW.published_at<=now(); END IF;
        IF TG_OP='UPDATE' THEN was_visible := OLD.status='published' AND OLD.deleted_at IS NULL; END IF;
        IF TG_OP='UPDATE' AND to_jsonb(OLD) IS NOT DISTINCT FROM to_jsonb(NEW) THEN RETURN NEW; END IF;
    END IF;
    -- Removing all publication pointers blocks even an identical later republication until
    -- its new job finishes. The authoritative status guard also applies to older transactions.
    IF was_visible AND NOT visible THEN
        DELETE FROM render_artifacts WHERE kind=k AND document_id=NEW.id;
    END IF;
    IF k<>'comment' AND (to_jsonb(NEW)->>'deleted_at') IS NOT NULL THEN
        DELETE FROM render_jobs WHERE kind=k AND document_id=NEW.id;
    ELSE
        PERFORM render_enqueue(k,NEW.id,v);
    END IF;
    RETURN NEW;
END $$;
CREATE TRIGGER render_post_change AFTER INSERT OR UPDATE OR DELETE ON posts
    FOR EACH ROW EXECUTE FUNCTION render_source_changed('post');
CREATE TRIGGER render_page_change AFTER INSERT OR UPDATE OR DELETE ON pages
    FOR EACH ROW EXECUTE FUNCTION render_source_changed('page');
CREATE TRIGGER render_comment_change AFTER INSERT OR UPDATE OF status,body_md,body_format OR DELETE ON comments
    FOR EACH ROW EXECUTE FUNCTION render_source_changed('comment');

CREATE FUNCTION render_tags_changed() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE doc uuid; v integer;
BEGIN
    doc := CASE WHEN TG_OP='DELETE' THEN OLD.post_id ELSE NEW.post_id END;
    SELECT version INTO v FROM posts WHERE id=doc AND deleted_at IS NULL;
    IF FOUND THEN PERFORM render_enqueue('post',doc,v); END IF;
    RETURN NULL;
END $$;
CREATE TRIGGER render_post_tag_change AFTER INSERT OR DELETE ON post_tags
    FOR EACH ROW EXECUTE FUNCTION render_tags_changed();

CREATE FUNCTION render_publish(k text, doc uuid, expected uuid, token uuid, renderer text,
                              result jsonb, media uuid[]) RETURNS boolean LANGUAGE plpgsql AS $$
DECLARE job render_jobs%ROWTYPE; artifact uuid := gen_random_uuid();
        slug_value text; old_previous uuid; old_key uuid;
        comment_text text; comment_format_value text; approved boolean;
BEGIN
    -- Take locks in the writer's order. No rendering or network I/O happens in this transaction.
    IF k='post' THEN
        SELECT CASE WHEN status='published' THEN slug END INTO slug_value
            FROM posts WHERE id=doc AND deleted_at IS NULL FOR SHARE;
    ELSIF k='page' THEN
        SELECT CASE WHEN status='published' THEN slug END INTO slug_value
            FROM pages WHERE id=doc AND deleted_at IS NULL FOR SHARE;
    ELSIF k='comment' THEN
        SELECT body_md,body_format,status='approved' INTO comment_text,comment_format_value,approved
            FROM comments WHERE id=doc FOR SHARE;
    ELSE RETURN false;
    END IF;
    IF NOT FOUND THEN RETURN false; END IF;
    SELECT * INTO job FROM render_jobs
        WHERE kind=k AND document_id=doc AND renderer_version=renderer
          AND generation=expected AND lease_token=token FOR UPDATE;
    IF NOT FOUND THEN RETURN false; END IF;

    INSERT INTO render_artifacts(render_key,kind,document_id,renderer_version,source_version,
                                 generation,manifest,media_ids,comment_body,comment_format,comment_approved)
        VALUES(artifact,k,doc,renderer,job.source_version,expected,result,coalesce(media,'{}'),
               comment_text,comment_format_value,approved);
    IF k='post' THEN
        INSERT INTO render_post_snapshots SELECT p.*,artifact FROM render_post_source p WHERE id=doc;
        INSERT INTO render_snapshot_tags SELECT artifact,tag_id FROM post_tags WHERE post_id=doc;
    ELSIF k='page' THEN
        INSERT INTO render_page_snapshots SELECT p.*,artifact FROM render_page_source p WHERE id=doc;
    END IF;
    -- A slug can have been reused while its previous owner's rename was still rendering.
    -- Once its authoritative new owner publishes, that URL serves just the new owner.
    IF slug_value IS NOT NULL THEN
        WITH displaced AS (
            DELETE FROM render_heads WHERE kind=k AND renderer_version=renderer
                AND public_slug=slug_value AND document_id<>doc RETURNING render_key,previous_key
        )
        DELETE FROM render_artifacts a USING displaced d WHERE a.render_key IN (d.render_key,d.previous_key);
    END IF;
    SELECT render_key,previous_key INTO old_key,old_previous FROM render_heads
        WHERE kind=k AND document_id=doc AND renderer_version=renderer FOR UPDATE;
    INSERT INTO render_heads(kind,document_id,renderer_version,render_key,previous_key,public_slug)
        VALUES(k,doc,renderer,artifact,old_key,slug_value)
        ON CONFLICT(kind,document_id,renderer_version) DO UPDATE SET
            render_key=excluded.render_key,previous_key=excluded.previous_key,public_slug=excluded.public_slug;
    IF old_previous IS NOT NULL THEN DELETE FROM render_artifacts WHERE render_key=old_previous; END IF;
    DELETE FROM render_jobs WHERE kind=k AND document_id=doc AND renderer_version=renderer;
    PERFORM pg_notify('sloray_render','');
    RETURN true;
END $$;
