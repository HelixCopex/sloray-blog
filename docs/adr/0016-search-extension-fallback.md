# ADR-0016: Available extension first with a rebuildable application tokenization fallback

**Status:** Accepted
**Date:** 2026-10-09

This ADR supersedes the deployment premise in ADR-0009 that "installation of the extension must be attempted first before the application fallback can be enabled."

Target deployments allow Postgres without the community C extension. The CI PG 16/17 images also do not have the Chinese extension installed. Application initialization cannot require a database superuser and cannot compile third-party C/C++ over the network. The migration first detects existing public.jiebacfg and public.zhcfg and verifies Chinese subword hits. When neither is available, it automatically selects jieba-rs + pg_catalog.simple. The state is stored in the database, and all APIs and workers use the same mode. The migration does not automatically modify the default text search config.

The added tokenized text and tsvector are both derived data. The original article remains the sole authoritative source. In database mode, a trigger keeps them in sync. In application mode, the content transaction writes the tokenized text, and a trigger then computes the weighted vector. The trigger compares the fingerprint of the authoritative field. Writes that bypass the application invalidate the old vector, and a worker rebuilds the invalid entries. Search may therefore briefly miss results, but it does not return a distorted old index. rebuild-search performs a full rebuild from the original text. Database mode also supports an SQL rebuild function.

Queries always go through websearch_to_tsquery. Application mode tokenizes the plain query fragments first, preserving quotes, OR, and exclusion operators. When a plain AND query returns less than one page, it can switch to OR as a whole. The cursor pins the query and the mode, so pagination for the two query types cannot mix. The index uses a plain GIN; at the current scale it can be created inside a transaction. Switching to a concurrent index for large tables requires a separate migration. You cannot use CREATE INDEX CONCURRENTLY directly while holding an existing transaction advisory lock.

References: [Postgres query construction](https://www.postgresql.org/docs/current/textsearch-controls.html),
[jieba-rs API](https://docs.rs/jieba-rs/0.11.0/jieba_rs/struct.Jieba.html).
