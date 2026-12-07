# ADR-0001: Keep two deployable units instead of splitting into microservices

**Status:** Accepted

## Context

The requirements mention "distributed". In engineering practice, teams easily translate this word into "split into more services, add a message queue, put it on K8s". For a blog, those approaches solve problems it does not have.

## Decision

The application has two deployable processes:

* `sloray-api` uses Rust (Axum and SeaORM) and is the sole data authority.
* `sloray-web` uses Astro SSR for rendering and partial navigation.

Add `sloray-worker` only when the application needs asynchronous processing for outbox delivery, derived images, or scheduled publishing. Do not provision it upfront.

## Rationale

1. **Splitting does not create availability.** On a single machine, if a VPS goes down, a deployment split into 5 processes fails the same way. Real availability comes from stateless processes, externalized state, backup/PITR, and read replicas.
2. **Splitting adds immediate costs.** You have to debug across processes, trace distributed requests, version contracts, coordinate deployments, and define timeout and retry behavior. Independent scaling offers little benefit for a read-heavy blog where writes are infrequent enough to count by the day.
3. **When business boundaries are unclear, splitting makes the wrong boundaries permanent.** There is not yet enough domain knowledge to judge whether "comments" and "counts" belong in the same service.

## Consequences

* When you need horizontal scaling, start several more `sloray-api` instances behind Caddy. `deploy/systemd/sloray@.service.in` is already a template unit.
* You achieve "distributed readiness" through **stateless processes + externalized state**, not through service splitting. See the checklist in section 4 of `docs/architecture.md`.

## Re-evaluation triggers

* The load characteristics of one path differ sharply from the rest (for example, search overwhelms the post read path).
* The scaling unit of a component differs from the process (for example, image processing that needs a GPU).
* The team grows large enough to need an independent release cadence.
