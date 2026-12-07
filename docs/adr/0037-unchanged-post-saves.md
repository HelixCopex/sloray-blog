# ADR-0037: No-change post saves keep the current version

- **Status:** Accepted
- **Date:** 2026-11-17
- **Supersedes**: The unconditional save rule in ADR-0027 that "each successful save still records a full title and body snapshot." Five-version retention, adjacent diffs, and body restore continue to apply.

The maintainer requires that a save with no changes relative to the previous save does not count as a saved version. Repeated save clicks can push valid history out of the five-version retention window. Relying on the browser alone to skip the request cannot constrain direct API calls or concurrent submissions.

Lock the post row in the content business layer's save transaction. Verify permissions and expected version first, then compare all editable fields: address, title, excerpt, body, status, publish time, cover, language, and tag set. Tag order and duplicate values do not constitute a change. When a published post omits publish time, retain the current timestamp. The editor preserves the full precision of unmodified times and preserves the post language.

A no-change request returns the current post. It does not update version / updated_at, and it does not write revisions, tags, search-derived data, or the purge outbox. An old expected version still returns 409. If any field actually changes, continue to update the post, record a snapshot, and trim to five versions in the same transaction. Changes to the excerpt or tags also count as a version. The existing contract that snapshots contain only the title and body continues to apply.

Do not change the schema, dependencies, or response DTO. After a binary rollback, the old program can still read and write; it will only produce duplicate saved versions again.
