# In-page search and site-wide search

Postgres is the source of truth for posts, pages, and full-text search. The `SearchIndex` trait leaves a seam for replacing the implementation in the future. The current implementation queries PostgreSQL directly and does not introduce a second search store. For the decision, see ADR-0009 and ADR-0016.

Pages index, in block order, the Markdown body, action button text, friend-link groups, site name and description, and custom component titles. Approved friend links enter the index when the page updates. Pending applications, component source code, and editorial notes are not searched.

## Dock search

Use the segmented control to the right of the search box to switch between **Site-wide** (全站) and **In-page** (文内). You can also switch with the left and right arrow keys. In-page search is available on posts and pages. It matches literal text in titles, summaries, and the rendered body, ignores case, and can span consecutive inline formatting. As you type, it shows the total count and highlights matches. Press Enter or the Down Arrow key to jump to the next match. Press Shift+Enter or the Up Arrow key to return to the previous match. It wraps after the first or last match. Collapsed content expands when you jump to it. The current match uses a separate highlight. Closing search removes the highlights. The clear icon next to the input clears the keywords. Click outside the search box or press Esc to collapse the search box. In-page search reuses the table of contents' 80 ms blur and 140 ms focus delays, jumps directly during the interval between the two delays, and retains search box focus and the current address.

## Current implementation

The search migration probes for installed `public.jiebacfg` and `public.zhcfg`, and verifies with "distributed blog architecture" that it can generate multiple tokens. If the probe succeeds, it uses the database extension. Otherwise, it automatically uses the application's `jieba-rs` plus built-in simple. The application ships a default dictionary with the program. The server does not need to install a Chinese C extension or change the global default search configuration.

The single-row `search_settings` record stores engine (database/app) and the regconfig name. The weighted title A, summary B, and body C of posts and pages are combined into search_vector. Each content type has a partial GIN index. Public queries return only published, non-deleted content. For posts, the publish time must also have passed.

Database mode tokenizes with triggers. App mode writes tokens and a source-text summary in the same transaction that saves a post or page. When authoritative text is modified directly via SQL, triggers invalidate the old tokenization. The worker regenerates it and does not continue to use old results. The worker processes up to 50 posts and 50 pages per batch. Existing pages are backfilled after an upgrade. You can also rebuild immediately with `sloray rebuild-search`.

Query entry point: `GET /api/v1/search?q=...&cursor=...&limit=...`.
Keywords are 1–300 characters. The default is 20 and the maximum is 50 results. Database mode uses `websearch_to_tsquery` to parse quoted phrases, OR, and -exclusion. App mode preserves operators and tokenizes text fragments first; it does not concatenate user input into SQL. When a plain AND query returns less than one page, it tries OR expansion. Quoted, exclusion-term, and explicit OR queries keep their original match conditions. Full matches come first. Within the same layer, it uses descending keyset order by raw relevance score, time, UUID, and content type. Posts use publish time; pages use update time. Results indicate type and partial match, and show a plain-text snippet near the matched terms. Matched terms in result titles and snippets are highlighted. The cursor binds the ranking version, keywords, expansion mode, engine, and config. An old cursor or a config change returns 422. The search page provides an entry point to restart the search from the first page. This is not a database snapshot across requests. When editing the body changes rank, paginated results may shift.

## Tag network and search relatedness

The home page reads the network from `GET /api/v1/tags/network`. Each tag's count includes only published, non-deleted posts whose publish time has passed. Two tags cover A and B posts, respectively. When both appear in C of those posts, the edge relatedness is:

```text
Relevance = C / (A + B − C) × C / (C + 1)
```

The first term is the Jaccard similarity of the two post sets. The second term gives more weight to repeated observations. When two tags co-occur only once, the maximum score is 0.5. Postgres first counts posts that use exactly the same tag combination, then expands the tag pairs within each combination. Co-occurrence counts preserve the actual number of posts. The home page uses these observations to group tags into peer topic groups.

For each tag, select the neighbor with the highest relatedness. Ties are broken by shared-post count, neighbor name, and ID, in that order. Two tags that select each other form a group, and their names serve as the group title. Tags along the strongest relatedness path to this pair join the same group. A post that occasionally spans two topics causes the API to return actual inter-group co-occurrence. As long as within-group relationships are stronger, each tag remains in its original group. Tags with no public co-occurrence are listed separately. Grouping has no minimum score. A cross-topic generic tag occupies only one slot on the home page and joins the group of its strongest neighbor. When attribution evidence is exactly equal, the tie-breaking rules above decide placement. This grouping is for browsing. Direct co-occurrence between two members in a group must still be confirmed by an edge between them.

The home page uses a total of 18 tag slots. It reserves up to two slots for genuinely isolated tags first. Topic groups are selected by the shared-post count for the representative word pair, relatedness, name, and ID, and each group selects at least two members. The groups then take turns adding members. It first takes the tag closest to the representative word pair, then compares the relatedness and shared-post count of its strongest edge. Grouping backtracks up to 16 steps. The 18 slots are no longer enough to show a longer connected path. The network API preserves the real relationships among all selected members. The 18 members correspond to at most 153 edges. If slots remain, it continues to add isolated tags. The full public directory provides access to tags beyond the home page.

A plain query trims leading and trailing whitespace from the whole text and matches it exactly or by prefix against tag display names and current link names. Matching ignores case. Spaces, plus signs, underscores, and hyphens in names are treated literally. Migration 19 creates an SP-GiST index for the `lower(...)` expressions of these two columns. `^@` can find prefixes directly. The two directional indexes on `post_tags` are reused between tags and posts. The `public_post_tags` view checks publish state at query time. After a post is renamed, withdrawn, or deleted, the next read reflects the change.

- **Posts and pages** are ranked in two layers. A full match enters the full-match layer when all search terms match or a tag name/link name matches exactly. Raw score R is the full-text density score `ts_rank_cd` plus the tag score (exact 1, prefix 0.4; for multiple matching tags, only the highest value). Among posts recalled by tags, if the untokenized title literally contains the full query, the text score is at least 1. This preserves title matches such as "cyanotype" where index and query token boundaries differ. The display score is derived from `55 + floor(45 × R / (1 + R))` in the full-match layer or `10 + floor(44 × R / (1 + R))` in the partial-match layer. The cursor uses the unrounded R. Ordering remains within the same display score.
- **Related tags** returns at most 12 items. A full-name or link-name match scores 100; a prefix match scores 85. The first 12 public tags from the direct matches above are the starting point. Neighbors that co-occur in the same posts score `55 + floor(29 × relevance)`. Tags that match posts on this page receive 15 to 54 points in proportion to the share of this page's posts they cover. Each tag keeps its highest evidence and shows the corresponding source. Ties are broken by public post count, name, and ID, in that order.
- **Query syntax**: When a query contains quotes, explicit OR, or a leading minus sign, full-text search continues to execute the original expression and disables tag expansion. This avoids introducing content that does not satisfy the expression. A plain multiword query can match a complete tag name containing spaces and can also discover tags from matched posts.

The real database regression for many tags includes 2048 disconnected equal-sized small clusters, a dense topic made up of 20 tags, multi-hop topics, weak bridges, isolated tags, cross-page reads, name/link prefix plans, combined tag and full-text hits, and content withdrawal. The test outputs the indexes actually used by the default plan and the query time for this run. [Tag discovery regression](../scripts/smoke-tag-discovery.py)

## Rebuild and configuration switching

```bash
sloray rebuild-search
```

Database mode rebuilds post and page vectors with triggers. App mode clears the vectors, then generates them in batches from authoritative text. Rebuilds are repeatable and do not depend on disk caches. You must rebuild after changing search_settings. Do not modify only the global `default_text_search_config`. All queries specify the configuration explicitly.

Before switching to an installed extension, verify Chinese tokenization first. Change the configuration in a maintenance window and invalidate the old vectors:

```sql
BEGIN;
UPDATE search_settings SET engine='database',config='public.jiebacfg' WHERE singleton;
UPDATE posts SET search_source=NULL,search_vector=NULL;
UPDATE pages SET search_source=NULL,search_vector=NULL;
COMMIT;
```

Then run rebuild-search. To switch back to app mode, use `engine='app',config='pg_catalog.simple'`, also invalidate the old vectors, and rebuild. SQL table and column names follow the migration. You do not need to install a separate "sloray-migrate" binary.

## Optional extension installation

`deploy/scripts/install-pg-jieba.sh` builds with the upstream CMake and recursive submodule process. `PG_CONFIG` must point to the development tools for the target database major version. After installation, explicitly create the extension in the application database and verify Chinese tokens with SQL. Installation is not a startup prerequisite.

```bash
sudo PG_CONFIG=/usr/lib/postgresql/17/bin/pg_config \
  deploy/scripts/install-pg-jieba.sh
```

`zhparser` can be probed as another configuration for deployed environments. The repository does not automatically install or modify dictionaries. The dictionary path, server ABI, and operational permissions of native extensions must be verified on the target host. `scripts/smoke-search.py` runs local no-extension mode, trigger invalidation and rebuild, Chinese matching, ranking/cursor, and load testing. See [verification.md](verification.md) for actual measurements. The script and browser tests share [test content](../scripts/search_fixtures.py), covering Chinese and English, numbers, phrases, code identifiers, mixed pagination, and content visibility. Set `SLORAY_TEST_SEARCH=only` and run `scripts/smoke-browser.py` to verify the search UI and table of contents navigation.

## Extension boundaries

Do not build a complex query language, custom dictionary UI, or multilingual spelling correction. If scale proves that PG FTS latency or functionality is insufficient, write an ADR to introduce an outbox to a separate index. Do not write to two authoritative stores at the same time. PG trigram fuzzy search is not part of the current public contract.
