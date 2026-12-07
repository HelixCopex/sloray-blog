# ADR-0007: Store sessions in a database table, not JWT

**Status:** Accepted

## Context

The admin backend requires login state. There are two common approaches: stateless JWT or server-side sessions.

## Decision

Use a `sessions` table + **opaque random token**:

* The client receives only the token's random value in an `httpOnly` + `Secure` + `SameSite=Lax` cookie.
* The database stores `token_hash` (`bytea`, unique index), **not plaintext**.
* Passwords use `argon2id` hashing.

## Rationale

1. **Revocable.** Logout, account ban, or password change invalidates all sessions. These are routine admin backend requirements. To do this with JWT, you must introduce a denylist. That reintroduces state while losing JWT's only advantage.
2. **Naturally multi-instance friendly.** Any API instance can validate the same session, with no "sticky sessions" and no shared secret distribution. JWT's statelessness has no practical benefit in a single-machine deployment.
3. **Difference in token leak surface.** If the database leaks, storing hashes means sessions cannot be taken over directly.
4. **Natural expiration and rotation.** `expires_at` is indexed, and cleanup is a plain `DELETE`.

## Consequences

* The sessions table needs a periodic cleanup job that deletes rows where `expires_at < now()`. The job runs in a worker, using `SKIP LOCKED` or a simple batched `DELETE ... LIMIT`.
* Cookie attributes: `httpOnly` (unreadable by JS), `Secure` (HTTPS only), `SameSite=Lax`. With the same-origin deployment in ADR-0002, these attributes all take effect correctly.
* Write operations require CSRF protection (`SameSite=Lax` + double-submit token), because the browser sends the cookie automatically.
