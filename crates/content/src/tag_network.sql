WITH memberships AS (
    SELECT post_id, tag_id, count(*) OVER (PARTITION BY post_id) AS tags_on_post
    FROM public_post_tags
), counts AS (
    SELECT tag_id, count(*) AS post_count,
           count(*) FILTER (WHERE tags_on_post > 1) AS connected_posts
    FROM memberships GROUP BY tag_id
), ranked AS (
    SELECT t.id, t.name, coalesce(t.link_slug, t.slug) AS slug, c.post_count, c.connected_posts,
           count(*) OVER () AS total_tags
    FROM counts c JOIN tags t ON t.id = c.tag_id
), seeds AS (
    SELECT * FROM ranked WHERE connected_posts > 0
    ORDER BY connected_posts DESC, post_count DESC, name, id LIMIT 9
), seed_pairs AS (
    SELECT a.id AS source, b.tag_id AS target, count(*) AS shared
    FROM seeds a JOIN memberships m ON m.tag_id = a.id
    JOIN post_tags b ON b.post_id = m.post_id AND b.tag_id <> a.id
    GROUP BY a.id, b.tag_id
), closest AS (
    SELECT DISTINCT ON (p.source) p.source, p.target
    FROM seed_pairs p JOIN seeds a ON a.id = p.source JOIN ranked b ON b.id = p.target
    ORDER BY p.source, tag_affinity(p.shared, a.post_count, b.post_count) DESC,
             p.shared DESC, b.name, b.id
), featured AS (
    SELECT source AS id FROM closest UNION SELECT target FROM closest
), nodes AS (
    SELECT r.* FROM ranked r LEFT JOIN featured f ON f.id = r.id
    ORDER BY (f.id IS NOT NULL) DESC, r.connected_posts DESC, r.post_count DESC, r.name, r.id
    LIMIT 18
), selected_memberships AS (
    SELECT m.post_id, m.tag_id FROM memberships m JOIN nodes n ON n.id = m.tag_id
), pairs AS (
    SELECT a.tag_id AS source, b.tag_id AS target, count(*) AS shared_posts
    FROM selected_memberships a JOIN selected_memberships b
      ON a.post_id = b.post_id AND a.tag_id < b.tag_id
    GROUP BY a.tag_id, b.tag_id
), edges AS (
    SELECT p.*, tag_affinity(p.shared_posts, a.post_count, b.post_count) AS affinity
    FROM pairs p JOIN nodes a ON a.id = p.source JOIN nodes b ON b.id = p.target
    ORDER BY affinity DESC, shared_posts DESC, source, target LIMIT 30
)
SELECT n.id, n.name, n.slug, n.post_count, n.total_tags, e.target, e.shared_posts, e.affinity
FROM nodes n LEFT JOIN edges e ON e.source = n.id
ORDER BY n.connected_posts DESC, n.post_count DESC, n.name, n.id, e.affinity DESC, e.target
