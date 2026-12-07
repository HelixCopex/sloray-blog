# ADR-0058: Domestic fallback order for comment avatars and nickname verification marks

- **Status:** Accepted
- **Date:** 2026-11-29
- Partially supersedes ADR-0055's avatar source and verification icon placement

A domestic deployment without a proxy must obtain email avatars when GitHub or Gravatar is unreachable. Comments authenticated through GitHub first try the GitHub user avatar, then share the email source with other comments. The worker first requests a 96-pixel avatar from Cravatar's domestic endpoint. It specifies `d=404` in the request to identify missing images. If the request fails, the worker continues to fetch an image from the QQ avatar service for numeric QQ email addresses. When available sources are exhausted, the page displays the first character of the nickname. The site continues to serve successfully fetched WebP images. [Cravatar official API](https://cravatar.com/developer/api)

Cravatar uses the MD5 of the email address after trimming leading and trailing whitespace and converting it to lowercase. Migration 15 adds a separate nullable field for it. The original email SHA-256 and verification records remain. Use the MD5 only to request images. Some historical comments can obtain an email address from the original QQ number, a site account, or a valid GitHub reader session. The site backfills these comments only if the result matches the SHA-256 at posting time. The site continues to use cached avatars. Public comments that are missing images and can be backfilled enter the existing avatar task queue. [Cravatar's SHA-256 support documentation](https://cravatar.com/document/cravatar-upgrade-sha256)

Use a site-distributed Material Symbols Rounded check mark next to the nickname. The check mark is green for email owners and blue for site identities, with a role label. Public discussion and admin moderation reuse the same attribution component.
