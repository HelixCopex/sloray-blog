WITH q AS (
    SELECT websearch_to_tsquery($1::regconfig, $2) AS exact,
           CASE WHEN $3::boolean
                THEN replace(plainto_tsquery($1::regconfig, $2)::text, ' & ', ' | ')::tsquery
                ELSE websearch_to_tsquery($1::regconfig, $2)
           END AS candidates
), hits AS (
    SELECT p.id, p.slug, p.title, p.summary, p.published_at, 'post'::text AS kind,
           p.search_vector @@ q.exact AS exact_match,
           ts_rank_cd(p.search_vector, CASE WHEN p.search_vector @@ q.exact THEN q.exact ELSE q.candidates END) AS rank
    FROM posts p, q
    WHERE p.status = 'published' AND p.deleted_at IS NULL AND p.published_at <= now()
      AND p.search_vector @@ q.candidates
    UNION ALL
    SELECT p.id, p.slug, p.title, p.summary, p.updated_at, 'page'::text,
           p.search_vector @@ q.exact,
           ts_rank_cd(p.search_vector, CASE WHEN p.search_vector @@ q.exact THEN q.exact ELSE q.candidates END)
    FROM pages p, q
    WHERE p.status = 'published' AND p.deleted_at IS NULL AND p.search_vector @@ q.candidates
), batch AS (
    SELECT * FROM hits
    WHERE $4::boolean IS NULL OR (exact_match, rank, published_at, id, kind) < ($4, $5::real, $6::timestamptz, $7::uuid, $8::text)
    ORDER BY exact_match DESC, rank DESC, published_at DESC, id DESC, kind DESC
    LIMIT $9
)
SELECT batch.*, concat(
    CASE WHEN snippet.start_at > 1 THEN '…' END,
    btrim(regexp_replace(substr(source.text, snippet.start_at, 180), '[[:space:]]+', ' ', 'g')),
    CASE WHEN length(source.text) >= snippet.start_at + 180 THEN '…' END
) AS excerpt
FROM batch
LEFT JOIN posts ON batch.kind = 'post' AND posts.id = batch.id
LEFT JOIN pages ON batch.kind = 'page' AND pages.id = batch.id
CROSS JOIN LATERAL (SELECT coalesce(posts.body_md, pages.body_md, '') AS text) body
CROSS JOIN LATERAL (
    SELECT min(nullif(strpos(lower(batch.summary), term), 0)) AS summary_at,
           min(nullif(strpos(lower(body.text), term), 0)) AS body_at
    FROM jsonb_array_elements_text($10::jsonb) AS terms(term)
) match_pos
CROSS JOIN LATERAL (
    SELECT CASE WHEN match_pos.summary_at IS NOT NULL OR (match_pos.body_at IS NULL AND batch.summary <> '')
                THEN batch.summary ELSE body.text END AS text,
           coalesce(match_pos.summary_at, match_pos.body_at, 1) AS position
) source
CROSS JOIN LATERAL (SELECT greatest(1, source.position - 54) AS start_at) snippet
ORDER BY batch.exact_match DESC, batch.rank DESC, batch.published_at DESC, batch.id DESC, batch.kind DESC
