# ADR-0070: CI runs by change scope, with the full gate only on main

- **Status:** Accepted. Partially revises the release CI premise of [ADR-0019](0019-linear-history-and-dev-releases.md) and item 1 of [ADR-0069](0069-ci-built-releases-for-sv1.md).
- **Date:** 2026-12-03

When only README or documentation changes, full CI still compiles Rust, starts PostgreSQL, installs a browser, and runs the release scripts to completion. This wastes maintainer time, and documentation commits overwhelm real code checks. At the same time, the same code has already gone through the eight checks on `dev`; after a push to `main`, the full matrix and packaging run again. In practice, full CI on `main` determines the release gate.

## Decision

1. The `CI` workflow first runs a `changes` job, using `scripts/classify-changes.py` to classify changes into three categories: backend, frontend, and deployment. Pushes to `dev` and PRs run only the relevant jobs. When a change touches unknown paths, `scripts/`, or workflows, run the full matrix conservatively.
2. Pure documentation changes do not run heavy jobs. A separate `Docs` workflow checks all Markdown for relative links, image paths, and heading anchors.
3. The full set of eight checks runs only on `main` pushes and manual `workflow_dispatch`. Full CI on `main` (eight checks, packaging, signing) is the only release gate. `release_gate.py` no longer requires full CI on `dev` to exist for the same SHA. The deployment summary now links to `main` CI.
4. The release process is unchanged. The version is committed to `dev`; after maintainer approval, fast-forward `main` and push the annotated version tag at the same time. When `main` CI fails or is canceled, stop the release. After a fix, rerun or release a new version.
5. The `main` ruleset continues to allow only maintainers to update it and requires linear history. Remove the required check rule that existed only for the `dev` full CI premise; `main` CI itself serves as the gate.

## Consequences

- Documentation changes take only a few minutes. `dev` checks for code changes run by impact scope, and the primary safeguard shifts to full CI on `main`.
- Partial checks on `dev` no longer cover all paths. If extra confirmation is needed before release, manually trigger the full `CI` workflow.
- A `main` CI failure blocks automatic deployment; maintainers must fix or rerun. You cannot release by disabling checks or bypassing rules.
- Classification rules and release gates are version-controlled with the workflow. Future adjustments must update `scripts/classify-changes.py`, `release_gate.py`, the contribution guide, and this ADR together.
