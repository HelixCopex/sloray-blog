# ADR-0061: Personal websites on comment avatars

- **Status:** Accepted, extends the URL counting in ADR-0059
- **Date:** 2026-11-29

Both ordinary guests and readers who verified an email through GitHub can make a personal website public on a single comment. The same person may leave different addresses for different remarks. The website is saved, moderated, and unapproved with the comment; historical comments and older clients that omit the field naturally stay empty. Email authentication proves only ownership of the chosen email.

Public comments use a validated absolute HTTP(S) URL as the avatar link, and only a legitimate address without credentials can be saved. Comment images continue to use this site's avatar source. The admin moderation card shows the full URL so moderators can see the destination before visiting it. Publishing an avatar link requires no fetching of the target page and creates no new third-party requests.

Each avatar link occupies one URL slot in the existing automated moderation rules, added to the count of HTTP(S) addresses in the body. The old form field `website` continues to drive spam filtering; the newly exposed field is `personal_website_url`. Migration 17 only adds a nullable column, so after rolling back the frontend and API, the old program can still write comments.

The old API ignores the new key in the JSON. When a personal website is filled in, the browser places the write object inside a `{"comment": ...}` envelope and uses the same submission endpoint. After a rollback, a new form that has not yet been closed gets an explicit failure and keeps the draft. The new API also accepts the earlier flat format, and both kinds of request share one validation and one transaction.
