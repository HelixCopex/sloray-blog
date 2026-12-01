, q AS (
    SELECT websearch_to_tsquery($1::regconfig, $2) AS exact,
           CASE WHEN $3::boolean
                THEN replace(plainto_tsquery($1::regconfig, $2)::text, ' & ', ' | ')::tsquery
                ELSE websearch_to_tsquery($1::regconfig, $2)
           END AS candidates
), tagged AS (
    SELECT pt.post_id, pt.published_at, bool_or(t.exact) AS exact_tag,
           strpos(lower(pt.title), i.prefix) > 0 AS literal_title
    FROM matching_tags t JOIN public_post_tags pt ON pt.tag_id = t.id CROSS JOIN input i
    GROUP BY pt.post_id, pt.published_at, pt.title, i.prefix
), signals AS (
    SELECT p.id, p.published_at, 'post'::text AS kind, p.search_vector @@ q.exact AS exact_match,
           ts_rank_cd(p.search_vector, CASE WHEN p.search_vector @@ q.exact THEN q.exact ELSE q.candidates END) AS text_rank,
           0::real AS tag_rank
    FROM render_public_posts p, q
    WHERE p.status = 'published' AND p.deleted_at IS NULL AND p.published_at <= now()
      AND p.search_vector @@ q.candidates
    UNION ALL
    SELECT p.id, p.updated_at, 'page', p.search_vector @@ q.exact,
           ts_rank_cd(p.search_vector, CASE WHEN p.search_vector @@ q.exact THEN q.exact ELSE q.candidates END), 0
    FROM render_public_pages p, q
    WHERE p.status = 'published' AND p.deleted_at IS NULL AND p.search_vector @@ q.candidates
    UNION ALL
    SELECT post_id, published_at, 'post', exact_tag OR literal_title,
           CASE WHEN literal_title THEN 1::real END,
           CASE WHEN exact_tag THEN 1.0 ELSE 0.4 END
    FROM tagged
), scored AS (
    SELECT id, published_at, kind, bool_or(exact_match) AS exact_match, coalesce(max(text_rank), 0) + max(tag_rank) AS rank,
           CASE WHEN max(tag_rank) = 0 THEN 'text' WHEN count(text_rank) > 0 THEN 'text_and_tag' ELSE 'tag' END AS match_reason
    FROM signals GROUP BY id, published_at, kind
), batch AS (
    SELECT * FROM scored
    WHERE $4::boolean IS NULL OR (exact_match, rank, published_at, id, kind) < ($4, $5::real, $6::timestamptz, $7::uuid, $8::text)
    ORDER BY exact_match DESC, rank DESC, published_at DESC, id DESC, kind DESC
    LIMIT $9
)
SELECT batch.*, coalesce(posts.slug, pages.slug) AS slug, coalesce(posts.title, pages.title) AS title,
    coalesce(posts.summary, pages.summary) AS summary,
    CASE WHEN batch.exact_match THEN 55 + floor(45 * batch.rank / (1 + batch.rank))
         ELSE 10 + floor(44 * batch.rank / (1 + batch.rank)) END::int AS relevance,
    concat(
    CASE WHEN snippet.start_at > 1 THEN '…' END,
    btrim(regexp_replace(substr(source.text, snippet.start_at, 180), '[[:space:]]+', ' ', 'g')),
    CASE WHEN length(source.text) >= snippet.start_at + 180 THEN '…' END
) AS excerpt
FROM batch
LEFT JOIN render_public_posts posts ON batch.kind = 'post' AND posts.id = batch.id
LEFT JOIN render_public_pages pages ON batch.kind = 'page' AND pages.id = batch.id
CROSS JOIN LATERAL (SELECT coalesce(posts.body_md, sloray_page_text(pages.body_md,pages.design), '') AS text, coalesce(posts.summary, pages.summary) AS summary) body
CROSS JOIN LATERAL (
    SELECT min(nullif(strpos(lower(body.summary), term), 0)) AS summary_at,
           min(nullif(strpos(lower(body.text), term), 0)) AS body_at
    FROM jsonb_array_elements_text($10::jsonb) AS terms(term)
) match_pos
CROSS JOIN LATERAL (
    SELECT CASE WHEN match_pos.summary_at IS NOT NULL OR (match_pos.body_at IS NULL AND body.summary <> '')
                THEN body.summary ELSE body.text END AS text,
           coalesce(match_pos.summary_at, match_pos.body_at, 1) AS position
) source
CROSS JOIN LATERAL (SELECT greatest(1, source.position - 54) AS start_at) snippet
ORDER BY batch.exact_match DESC, batch.rank DESC, batch.published_at DESC, batch.id DESC, batch.kind DESC
