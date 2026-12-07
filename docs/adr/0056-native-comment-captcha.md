# ADR-0056: Verify the FCaptcha comment checkbox in Axum

**Status:** Accepted, with the comment entry point partially superseded by [ADR-0057](0057-invisible-comments-and-site-accounts.md)

**Date:** 2026-11-29

The blog already has two stateless API instances and one Postgres. Comments require issuance, verification, and redemption on any instance. The same guest using several instances must still be subject to the same quota. The maintainer selected the official WebDecoy FCaptcha checkbox and required comment verification to be completed in the existing Rust process.

The browser loads the official script from the same origin as the site only when a guest first opens the comment box. The component is pinned to 1.53.0, the script SHA-256 is `0ddd3ce8aaf4a035df589de8abf21f9ebe0d1dad1e12806682106bcde81f546f`, and the MIT license is distributed with the client and Rust port. The protocol, browser scoring, and tickets live in `sloray-captcha`; the HTTP layer provides only the challenge and verification endpoints required for comments on this site. The scope is the checkbox protocol, proof of work, and browser evidence scoring. The general-purpose credits API, TLS fingerprint service, and third-party IP reputation lookups in the standalone service are out of deployment scope. [Pinned upstream source](https://github.com/WebDecoy/FCaptcha/tree/a6f4ac33c4eb7f0b149810344d8cafa0455e3dd3)

The challenge binds the site Origin, redacted client address, random nonce, and validity period. The server verifies the wait time, proof of work, and raw signal digest. The server issues a five-minute random ticket only after verification, and the database stores only the digest. Posting a comment and consuming the ticket share one database transaction. Failed verification can be retried; concurrent duplicate submissions can succeed only once. Short-term scores for suspicious behavior and request frequency adjust the challenge cost. A worker periodically cleans up expired data. Raw browser signals in requests are processed only during verification.

When you upgrade the component or change scoring, run `node scripts/check-comment-scoring.mjs <checkout>` on the pinned upstream checkout against checkbox samples, then run `python3 scripts/smoke-comment-captcha.py <checkout>` to verify the real two-instance flow. API tests use a separate test database; deployment does not require an additional captcha process or key.
