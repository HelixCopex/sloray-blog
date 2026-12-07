# ADR-0015: Shared database rate limiting and single-binary background work

- **Status:** Accepted
- The comment plain-text display portion is superseded by [ADR-0055](0055-comment-threads-and-email-proof.md).
- **Date:** 2026-10-09

When two API instances each use in-process rate limiting, the global quota becomes two quotas. A rolling restart also clears the window. Login, comments, views, and likes use Postgres fixed-window atomic upserts, counting by client address after redaction with a random salt in the database. Only the X-Real-IP from a loopback upstream is trusted, and Nginx must overwrite that header. Shared NAT may share a quota. When the database is unavailable, write requests fail closed.

Views are deduplicated by UTC day, post, and redacted IP + bounded User-Agent; the system does not claim exact unique visitors. The same NAT and browser may be merged, and changing browsers may produce duplicates. This is the tradeoff for avoiding a permanent tracking cookie. Likes are open only to logged-in users, with a unique constraint on user/post guaranteeing idempotence. Aggregate counters and the authoritative record are written in the same transaction, and a rebuild-stats command is provided to rebuild them.

Background work continues to use the single sloray binary, with a new worker subcommand. A systemd timer can schedule worker --once, which reloads configuration on each run. Resident mode is for development. Scheduled publishing uses FOR UPDATE SKIP LOCKED, so overlapping workers do not publish twice. Comment bodies are displayed as plain text for now, the Markdown source field is retained, and raw HTML execution is not allowed.

Both HTML admin forms and JSON write requests use a double-submit CSRF token. Password computation moves to a blocking thread so Argon2 does not occupy async runtime threads.
