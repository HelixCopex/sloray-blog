, direct AS (
    SELECT t.id, t.exact, count(*) AS post_count
    FROM matching_tags t JOIN public_post_tags pt ON pt.tag_id = t.id
    GROUP BY t.id, t.exact
), anchors AS (
    SELECT d.*, t.name FROM direct d JOIN tags t ON t.id = d.id
    ORDER BY d.exact DESC, d.post_count DESC, t.name, d.id LIMIT 12
), pairs AS (
    SELECT a.id AS anchor, neighbor.tag_id AS id, count(*) AS shared
    FROM anchors a JOIN public_post_tags pt ON pt.tag_id = a.id
    JOIN public_post_tags neighbor ON neighbor.post_id = pt.post_id AND neighbor.tag_id <> pt.tag_id
    GROUP BY a.id, neighbor.tag_id
), article_matches AS (
    SELECT pt.tag_id AS id, count(*) AS articles
    FROM jsonb_array_elements_text($2::jsonb) hit
    JOIN public_post_tags pt ON pt.post_id = hit.value::uuid
    GROUP BY pt.tag_id
), candidates AS (
    SELECT id FROM anchors UNION SELECT id FROM pairs UNION SELECT id FROM article_matches
), counts AS (
    SELECT pt.tag_id AS id, count(*) AS post_count
    FROM candidates c JOIN public_post_tags pt ON pt.tag_id = c.id
    GROUP BY pt.tag_id
), scores AS (
    SELECT id, CASE WHEN exact THEN 100 ELSE 85 END AS relevance,
           CASE WHEN exact THEN 'exact' ELSE 'prefix' END AS match_reason, NULL::text AS via
    FROM anchors
    UNION ALL
    SELECT p.id, 55 + floor(29 * tag_affinity(p.shared, a.post_count, c.post_count))::int,
           'cooccurrence', a.name
    FROM pairs p JOIN anchors a ON a.id = p.anchor JOIN counts c ON c.id = p.id
    UNION ALL
    SELECT id, 15 + (39 * articles / greatest(1, jsonb_array_length($2::jsonb)))::int, 'article', NULL
    FROM article_matches
), best AS (
    SELECT DISTINCT ON (id) * FROM scores ORDER BY id, relevance DESC, via
)
SELECT t.id, t.name, coalesce(t.link_slug, t.slug) AS slug, c.post_count, b.relevance, b.match_reason, b.via
FROM best b JOIN tags t ON t.id = b.id JOIN counts c ON c.id = b.id
ORDER BY b.relevance DESC, c.post_count DESC, t.name, t.id LIMIT 12
