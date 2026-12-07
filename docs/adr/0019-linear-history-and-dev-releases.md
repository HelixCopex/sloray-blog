# ADR-0019: Linear history and dev-driven manually approved releases

**Status:** Accepted. The requirement for full CI before release is partially amended by [ADR-0070](0070-ci-scoped-checks-and-main-release-gate.md).
**Date:** 2026-10-09

## Constraints

The project maintainer requires day-to-day development commits to go to `dev`; the main branch stores only approved release versions.
The maintainer decides version increments and release timing; CI or coding agents must not decide them independently.
All branches require linear history. The release commit on the main branch must be identical to the commit on the development branch that passed CI.
The existing CI push trigger scope does not include `dev`, so it cannot provide verification evidence for this release precondition.

## Decision

Use `dev` for integration development and `main` as the release branch. Merge commits are prohibited on all branches, and history rewrites are prohibited on the shared `dev` / `main` branches. Temporary branches are arranged into a fast-forwardable commit chain before integration.
CI adds a push trigger for `dev` and a linear history check on the actual source branch.

The maintainer first approves the release and the target version number; the version change is still committed to `dev`. The latest commit containing the version change must pass the full push CI again, and the approved SHA, version number, and CI run are recorded.
For each release, advance `main` once with `--ff-only` to that SHA, then create the corresponding version tag.
Continue development on `dev` after the release. Urgent fixes follow the same process.

Do not use squash/rebase merges for releases, because they change the SHA of verified commits. Do not use merge commits, because they break linear history.

## Consequences

Contributors and coding agents must commit subsequent changes to `dev`; a successful CI run does not constitute release authorization.
When fast-forward fails, the development branch has new commits, or CI has not fully succeeded, the release must be re-coordinated and re-confirmed.
Repository documentation and CI record the workflow conventions. Remote access control still requires the maintainer to configure GitHub rules. Do not mistake local Git configuration or documentation claims for hosted platform protection that is in effect.

For specific procedures and verification requirements, see the [contributing guide](../../CONTRIBUTING.md).
