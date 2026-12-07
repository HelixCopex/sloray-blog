# ADR-0027: Five-version revision retention and editor body restore

**Status:** Accepted

**Date:** 2026-10-11

The unconditional save rule is superseded by ADR-0037. The remaining decisions continue to apply.

## Constraints

Maintainers require the database to keep only the five most recent revisions per post. The page presents revisions as diffs between adjacent versions. Restore should let the user continue editing. Restore replaces only the body in the current editor; it must not directly overwrite the saved post. Existing revisions contain only the title and Markdown body. They have no historical values for excerpt, tags, or publish settings.

## Decision

Every successful save still records a full snapshot of the title and body. The current save result counts toward the five versions. The application writes revisions within the transaction that saves the post. The application deletes records after the fifth version, ordered by created_at DESC, id DESC. It continues to use a post row lock and a conditional update on version. If the save fails, revision writes and pruning roll back together. The application prunes existing records by adding a data migration. The table schema remains compatible with the old binary. The application does not modify released migrations.

The page displays title and body diffs between adjacent versions. The page hides unchanged lines. The oldest retained version has no earlier baseline. The page shows only an explanation and a restore button; it does not store an additional sixth snapshot or historical patches. Diff computation and output have limits. When the limits are exceeded, the snapshot can still be restored. Full snapshots remain the restore source. The API's DTOs, pagination, and permissions remain compatible.

A reset replaces only the Markdown body in the browser. A reset updates the preview, word count, and unsaved-change detection, and provides one undo. The title, excerpt, tags, cover, publish status, and current version do not change on reset. The application generates a new revision only after the user saves. After a successful save, the application refreshes the history panel and clears the undo record. A history read failure does not change the save result.

## Consequences and rollback

Pruning is an explicitly approved irreversible data-retention policy. Neither a down migration nor a binary rollback can restore deleted versions. Only earlier database backups might contain this content. The migration does not drop tables or columns, and the old binary can still run. However, when the old application saves, it might generate more than five revisions again. After the new application is restored, it continues pruning on the next save. Increasing the retention count preserves only future records; it cannot recover past records. The application adds no dependencies, storage, or restore write endpoint.
