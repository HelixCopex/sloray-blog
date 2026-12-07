# ADR-0059: Site rules decide the initial visibility of new comments

- **Status:** Accepted
- **Date:** 2026-11-29
- Partially supersedes the decision in ADR-0055 and ADR-0057 to put guest and GitHub comments uniformly into pending review.

The two APIs must use the same set of rules. The site owner can edit a versioned single-row setting in Postgres on the moderation page. Automatic approval is off by default, and the upgrade preserves the existing queue and historical comment states. A rule change must carry the version read at the time of reading, so two pages do not overwrite each other.

After the existing identity verification, rate limiting, guest ticket redemption, and quote validation for a new comment, read the rules, write the comment, and decide whether to publish it, all in the same transaction. Accounts on this site publish directly. Other identities must be explicitly selected and also meet the limits on body length, HTTP(S) address marker count, and quote count. If the nickname or body contains a hold-for-review word, the comment is sent to manual moderation. Hold-for-review word matching is literal and case-insensitive. These explainable conditions let the site owner identify settings that are too strict, and they work for deployments that require no external services. The automatic rule decides only whether to approve or hold for review. Spam status is set manually.

Each new comment retains the decision reason from submission time, and when a rule is used, the version is saved with the comment. Manual status changes do not overwrite this record. Only moderation queues authorized to handle that comment display the reason, and only the site owner can read or write rule details. Use the existing approval transaction to trigger avatar and cache tasks. After a rollback to the old program, newly submitted guest and GitHub comments return to manual pending review.
