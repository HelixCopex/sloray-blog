# ADR-0067: The only site owner account that can log in

- **Status:** Accepted
- **Date:** 2026-12-01
- Partially supersedes ADR-0057's decision that author accounts can post new comments with this site's identity.

This site serves a single writer. The previous version let the site owner create authors and other administrators, and posts, revisions, comments, and media could all reference these users. The upgrade must determine who can continue to log in, and must preserve the author attribution that readers see.

The single-row `site_account` record in Postgres binds the site owner's user ID. Existing sites select the earliest-created administrator; if creation times are equal, they select the one with the smallest ID. New sites bind the record when creating the installation administrator. Both login and session reads validate this binding. Historical user records continue to be used for content association and attribution. The account list that remains compatible with old clients returns only the site owner. The create endpoint returns 409 for creation requests that are already authorized. GitHub reader identity continues to be used for comments.

The site owner can choose the avatar source and change the password in a separate form. This site serves the configured avatar to the site owner's account page and to comments with an identity marker. Avatars for guests, GitHub readers, and legacy authors continue to follow ADR-0058. Changing the password requires verifying the current password and revoking all sessions for that account in the same transaction that updates the Argon2id hash. Each device logs in again with the new password.

The migration adds the site owner table, the initial binding, and a trigger that reissues jobs when automatic avatars are restored. Old binaries can read the existing data and continue to use their original multi-account login rules. When the new version starts again, it still handles login and sessions according to the saved site owner binding.
