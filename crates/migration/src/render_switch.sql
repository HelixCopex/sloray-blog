CREATE FUNCTION render_prepare(renderer text) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
    IF renderer IS NULL OR length(renderer) NOT BETWEEN 1 AND 200 THEN
        RAISE EXCEPTION 'invalid renderer version';
    END IF;
    UPDATE render_control SET candidate_version=renderer;
    -- Abandoned candidate releases are collectible. Keep the active release and the
    -- immediately preceding release available for deployment rollback.
    DELETE FROM render_jobs j USING render_control c
        WHERE j.renderer_version IS DISTINCT FROM c.active_version
          AND j.renderer_version IS DISTINCT FROM c.candidate_version
          AND j.renderer_version IS DISTINCT FROM c.previous_version;
    DELETE FROM render_artifacts a USING render_control c
        WHERE a.renderer_version IS DISTINCT FROM c.active_version
          AND a.renderer_version IS DISTINCT FROM c.candidate_version
          AND a.renderer_version IS DISTINCT FROM c.previous_version;
END $$;

CREATE FUNCTION render_backfill(renderer text,batch integer) RETURNS integer LANGUAGE plpgsql AS $$
DECLARE added integer := 0; target record; current_version integer;
BEGIN
    PERFORM 1 FROM render_control WHERE renderer IN (candidate_version,active_version) FOR SHARE;
    IF NOT FOUND THEN RAISE EXCEPTION 'renderer has not been prepared'; END IF;
    FOR target IN
        SELECT s.kind,s.document_id FROM render_inventory s
        LEFT JOIN render_heads h ON (h.kind,h.document_id,h.renderer_version)=(s.kind,s.document_id,renderer)
        LEFT JOIN render_artifacts a ON a.render_key=h.render_key
        WHERE a.source_version IS DISTINCT FROM s.source_version
          AND NOT EXISTS(SELECT FROM render_jobs j WHERE (j.kind,j.document_id,j.renderer_version)=(s.kind,s.document_id,renderer))
        ORDER BY s.kind,s.document_id LIMIT least(greatest(batch,1),1000)
    LOOP
        -- A concurrent deletion cannot leave a source-less job, and a new edit cannot
        -- lose its newer generation to a backfill that saw an earlier source snapshot.
        IF target.kind='post' THEN
            SELECT version INTO current_version FROM posts
                WHERE id=target.document_id AND deleted_at IS NULL FOR SHARE;
        ELSIF target.kind='page' THEN
            SELECT version INTO current_version FROM pages
                WHERE id=target.document_id AND deleted_at IS NULL FOR SHARE;
        ELSE
            SELECT 1 INTO current_version FROM comments WHERE id=target.document_id FOR SHARE;
        END IF;
        IF FOUND THEN
            INSERT INTO render_jobs(kind,document_id,renderer_version,source_version)
                VALUES(target.kind,target.document_id,renderer,current_version) ON CONFLICT DO NOTHING;
            IF FOUND THEN added := added + 1; END IF;
        END IF;
    END LOOP;
    IF added>0 THEN PERFORM pg_notify('sloray_render',''); END IF;
    RETURN added;
END $$;

CREATE FUNCTION render_covered(renderer text) RETURNS boolean LANGUAGE sql STABLE AS $$
    SELECT NOT EXISTS(SELECT FROM render_inventory s
        LEFT JOIN render_heads h ON (h.kind,h.document_id,h.renderer_version)=(s.kind,s.document_id,renderer)
        LEFT JOIN render_artifacts a ON a.render_key=h.render_key
        WHERE s.required AND (a.source_version IS DISTINCT FROM s.source_version OR EXISTS(
            SELECT FROM render_jobs j WHERE (j.kind,j.document_id,j.renderer_version)=(s.kind,s.document_id,renderer)
        )))
$$;

CREATE FUNCTION render_activate(renderer text) RETURNS boolean LANGUAGE plpgsql AS $$
DECLARE cfg render_control%ROWTYPE;
BEGIN
    SELECT * INTO cfg FROM render_control FOR UPDATE;
    IF renderer IS NULL OR (renderer IS DISTINCT FROM cfg.candidate_version
           AND renderer IS DISTINCT FROM cfg.previous_version AND renderer IS DISTINCT FROM cfg.active_version)
        THEN RETURN false; END IF;
    IF renderer=cfg.active_version THEN RETURN true; END IF;
    IF NOT render_covered(renderer) THEN RETURN false; END IF;
    UPDATE render_control SET active_version=renderer,previous_version=cfg.active_version,candidate_version=NULL;
    RETURN true;
END $$;

CREATE FUNCTION render_disable() RETURNS void LANGUAGE plpgsql AS $$
DECLARE cfg render_control%ROWTYPE;
BEGIN
    SELECT * INTO cfg FROM render_control FOR UPDATE;
    IF cfg.active_version IS NOT NULL AND NOT render_covered(cfg.active_version) THEN
        RAISE EXCEPTION 'public content is still awaiting rendering; complete pending tasks before changing readers';
    END IF;
    UPDATE render_control SET previous_version=coalesce(active_version,previous_version),
        active_version=NULL,candidate_version=coalesce(candidate_version,active_version);
END $$;
