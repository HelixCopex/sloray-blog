matching_tags AS (
    SELECT t.id, lower(t.name) = i.prefix OR lower(coalesce(t.link_slug, t.slug)) = i.prefix AS exact
    FROM tags t, input i
    WHERE lower(t.name) ^@ i.prefix OR lower(coalesce(t.link_slug, t.slug)) ^@ i.prefix
)
