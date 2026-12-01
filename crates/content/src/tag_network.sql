WITH RECURSIVE article_tags AS (
    SELECT array_agg(tag_id ORDER BY tag_id) AS ids
    FROM public_post_tags GROUP BY post_id
), patterns AS (
    -- Expand a repeated combination only once, preserving its article count.
    SELECT ids, count(*) AS articles FROM article_tags GROUP BY ids
), usage AS (
    SELECT id, sum(p.articles)::bigint AS post_count
    FROM patterns p CROSS JOIN LATERAL unnest(p.ids) id GROUP BY id
), labels AS (
    SELECT t.id, t.name, coalesce(t.link_slug, t.slug) AS slug, u.post_count
    FROM usage u JOIN tags t ON t.id = u.id
), pairs AS (
    SELECT a.id AS source, b.id AS target, sum(p.articles)::bigint AS shared_posts
    FROM patterns p
    CROSS JOIN LATERAL unnest(p.ids) WITH ORDINALITY a(id, position)
    CROSS JOIN LATERAL unnest(p.ids[(a.position::int + 1):]) b(id)
    GROUP BY a.id, b.id
), weighted AS (
    SELECT p.*, tag_affinity(p.shared_posts, a.post_count, b.post_count) AS affinity
    FROM pairs p JOIN usage a ON a.id = p.source JOIN usage b ON b.id = p.target
), directed AS (
    SELECT source, target, shared_posts, affinity FROM weighted
    UNION ALL
    SELECT target, source, shared_posts, affinity FROM weighted
), nearest AS (
    -- Only the strongest link determines membership. Other links survive in the output.
    SELECT DISTINCT ON (d.source) d.*
    FROM directed d JOIN labels t ON t.id = d.target
    ORDER BY d.source, d.affinity DESC, d.shared_posts DESC, t.name, t.id
), isolated AS (
    SELECT t.id, row_number() OVER (ORDER BY t.post_count DESC, t.name, t.id) AS position
    FROM labels t WHERE NOT EXISTS (SELECT FROM nearest n WHERE n.source = t.id)
    ORDER BY position LIMIT 18
), budget AS (
    SELECT 18 - least(count(*)::int, 2) AS member_slots FROM isolated
), cores AS (
    SELECT a.id AS first_id, b.id AS second_id,
           row_number() OVER (ORDER BY ab.shared_posts DESC, ab.affinity DESC,
                                       a.name, b.name, a.id, b.id) AS group_no
    FROM nearest ab JOIN nearest ba ON ba.source = ab.target AND ba.target = ab.source
    JOIN labels a ON a.id = ab.source JOIN labels b ON b.id = ab.target
    WHERE (a.name, a.id) < (b.name, b.id)
    ORDER BY group_no LIMIT (SELECT member_slots / 2 FROM budget)
), members(group_no, tag_id, depth, title_order, affinity, shared_posts) AS (
    SELECT c.group_no, representative.id, 0, representative.title_order, 0::float8, 0::bigint
    FROM cores c CROSS JOIN LATERAL (VALUES (c.first_id, 1), (c.second_id, 2)) representative(id, title_order)
    UNION ALL
    SELECT m.group_no, n.source, m.depth + 1, 3, n.affinity, n.shared_posts
    FROM members m JOIN nearest n ON n.target = m.tag_id
    WHERE m.depth < 16 AND NOT EXISTS (
        SELECT FROM cores c WHERE n.source = c.first_id OR n.source = c.second_id
    )
), member_order AS (
    SELECT m.tag_id, m.group_no, row_number() OVER (
        PARTITION BY m.group_no ORDER BY m.depth, m.title_order, m.affinity DESC,
                                         m.shared_posts DESC, t.name, t.id
    ) AS position
    FROM members m JOIN labels t ON t.id = m.tag_id
), selected AS (
    SELECT * FROM member_order ORDER BY position, group_no LIMIT (SELECT member_slots FROM budget)
), nodes AS (
    SELECT tag_id, group_no, position FROM selected
    UNION ALL
    (SELECT id, NULL::bigint, position FROM isolated ORDER BY position
     LIMIT (SELECT 18 - count(*) FROM selected))
), edges AS (
    SELECT w.* FROM weighted w JOIN nodes a ON a.tag_id = w.source JOIN nodes b ON b.tag_id = w.target
)
SELECT t.id, t.name, t.slug, t.post_count, n.group_no, (SELECT count(*) FROM labels) AS total_tags,
       e.target, e.shared_posts, e.affinity
FROM nodes n JOIN labels t ON t.id = n.tag_id LEFT JOIN edges e ON e.source = n.tag_id
ORDER BY n.group_no NULLS LAST, n.position, t.id, e.affinity DESC, e.target
