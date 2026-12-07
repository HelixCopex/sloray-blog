# ADR-0055: Quotation threads and comment email verification

- **Status:** Accepted. The posting entry points are partly superseded by [ADR-0057](0057-invisible-comments-and-site-accounts.md). Avatar sources and checkmark placement are superseded by [ADR-0058](0058-domestic-comment-avatars.md). The initial moderation status of guest comments and GitHub comments is partly superseded by [ADR-0059](0059-comment-moderation-policy.md).
- **Date:** 2026-11-29
- Supersedes the plain-text comment policy in ADR-0015 and the reply-target interaction in ADR-0023.

Readers need to quote multiple points in one comment and read a single discussion on its own. A reply tree can express only one parent node, and moderating an ancestor changes the visibility of the entire subtree. A comment's posting identity, avatar, and quotation relationships each have a different lifecycle.

## Data and display

Each comment belongs to one post and a stable `thread_id`. A new topic creates a thread from the ID of its first comment. Creating a quotation from a comment continues that thread. Posting directly in the single-thread view also adds the comment to the current thread. All comments visible on the current page can become ordered quotation cards. Cross-thread quotations preserve each thread's affiliation. The post timeline runs newest to oldest, and a thread runs oldest to newest; cursors are isolated by post and view. Card links can locate the target across pagination. After unapproval, the comment disappears from public lists. A card that quotes it shows only a notice that the comment is not visible. Other approved comments remain readable.

Migration 13 backfills threads from the roots of the old reply tree, and old parent relationships become the first quotation card. Approved replies that were hidden because an ancestor was hidden return to pending review. Old bodies retain plain-text format. New comments use a separate Markdown node allowlist that supports paragraphs, emphasis, blockquotes, lists, code, and HTTP(S) links. All body characters are escaped, and image nodes take only alt text. The comment area uses the same renderer for public and moderation views. Kaomoji are stored as plain text.

## Email ownership

Guests provide a nickname and email, complete human verification, and then submit. Readers can also post through GitHub OAuth by selecting one GitHub-verified email. The server uses a separate reader cookie and short-lived session, identifies the authorizing user by GitHub user ID, and accepts selections only from the server-side verified email set. Each authenticated comment records a digest of the selected email, the GitHub ID, and the verification time. The green checkmark next to the avatar means that, when the comment was posted, GitHub had verified that the poster owns the selected email. Guests with the same email and historical records do not receive the checkmark. Both entry points go to pending review. Site moderation roles and reader sessions are independent of each other. [GitHub email API](https://docs.github.com/en/rest/users/emails#list-email-addresses-for-the-authenticated-user)

## Avatars and privacy

Authenticated comments use GitHub avatars first. Numeric QQ email addresses then try QQ avatars. Finally, all email addresses try a Gravatar SHA-256 lookup; if no image is available, the first character of the nickname is displayed. For regular email addresses, the system persists only a digest; for numeric QQ email addresses, it also retains the number needed to fetch the avatar. The full verified email list is stored only in the short-lived reader session, and the public DTO returns only display information. Avatar services may receive a GitHub ID, a QQ number, or an email digest, respectively. [Gravatar request documentation](https://docs.gravatar.com/sdk/images/)

When a comment is approved, the database writes an avatar outbox task in the same transaction. The existing worker visits fixed sources in order and limits redirects, download size, and decode dimensions. On success, it stores a small WebP in Postgres. Browsers read it by same-origin comment ID. On read, the server rechecks the public status of the post and comment. If a third-party service is temporarily unreachable, the comment still displays. For deployment and rollback, see the [deployment manual](../deployment.md#comment-authentication-and-upgrading-from-older-versions).
