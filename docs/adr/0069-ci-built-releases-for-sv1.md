# ADR-0069: Automatic deployment of main to SV1 after CI passes

**Status:** Accepted; supersedes the formal build location decision in [ADR-0011](0011-build-on-vps.md).
The full dev CI prerequisite in item 1 is partially amended by [ADR-0070](0070-ci-scoped-checks-and-main-release-gate.md).

SV1 runs two API instances, PostgreSQL, Astro, and renderer processes at the same time. The host has two cores and about 2 GiB of memory; swap was not enabled when it was brought into service. Release builds can compete with serving processes for CPU and memory. Separate build artifacts also allow verification of the binaries, SSR entry points, and renderer that are actually distributed before install. The maintainer chose to have Actions deliver over SSH and show the final go-live result.

1. The maintainer still approves the version per [ADR-0019](0019-linear-history-and-dev-releases.md), records the full dev push CI for the same SHA, and fast-forwards main, while also pushing an annotated version tag.
2. CI for main builds packages with a fixed Debian 12 amd64 build image and fixed Rust and Node versions, capped at Debian 12's glibc 2.36. It signs the provenance attestation only after all eight existing checks and the installation-package smoke test pass. CD verifies the same SHA, tag, CI run, and installation package.
3. SV1 receives installation packages with provenance attestation through a separate SSH identity that permits only the release protocol. The receiving side has a single-host deployment lock and revalidates public Git refs. The installation runs under systemd so the upload connection does not control the lifecycle of the service switchover.
4. Continue switching APIs one at a time and accept brief restarts of the single-instance SSR. Failure recovery restores the existing application, systemd units, and reads of compatible rendered artifacts. The deployment process must record the old version and the activated renderer so it can recover if the host job is interrupted.

This introduces GitHub artifacts, restricted SSH keys, and host-side provenance verification. Operations must monitor artifact retention, key rotation, old read-side compatibility, and configuration availability. Manual source and offline installation paths remain available for other deployments.
