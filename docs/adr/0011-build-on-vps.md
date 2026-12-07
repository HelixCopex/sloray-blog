# ADR-0011: Compile and deploy on the VPS instead of building binaries in CI

**Status:** Accepted. Superseded by [ADR-0069](0069-ci-built-releases-for-sv1.md) (official release).

## Context

You can deploy in two ways:

1. **CI build + distribute binaries**: GitHub Actions compiles `sloray-api`,
   packages it into a tarball, and transfers it over SSH to the server for installation.
2. **Compile on the target machine**: on the server, run `git pull` + `cargo build --release`,
   build the frontend locally with `pnpm build`, then switch atomically.

We first chose option 1. We later changed to option 2.

## Decision

Adopt option 2. CI only acts as a **quality gate** (`fmt` / `clippy` / `test` / migration smoke test / `astro check`)
and no longer produces or distributes binaries.

## Rationale

1. **The glibc compatibility problem disappears entirely.** This was the most subtle problem with option 1: the glibc
   version that the binary links against is the **minimum** requirement of the runtime environment. Debian 12 is 2.36. If CI builds on
   ubuntu-24.04 (2.39), the binary fails on Debian 12 with
   `GLIBC_2.39 not found`. Option 2 links against the local libc, so this problem does not exist,
   and it also removes implicit constraints such as "the build machine version must be pinned."
2. **One fewer supply chain.** You do not need artifact storage, a deployment SSH private key,
   `DEPLOY_*` secrets, or cross-machine version alignment.
3. **Incremental compilation makes routine releases fast.** `target/` is reused across releases: a measured cold compile took 203 seconds,
   while an incremental recompile after a change to one part of the application code took only **32 seconds**. Option 1 performs a full link every time.
4. **For a single-machine deployment, "the build environment matches the runtime environment" is more valuable than "build once, deploy in many places."**
   The latter is intended for multiple servers, and here there is only one.

## Costs (measured, see docs/deployment.md)

| Item | Measured value |
|---|---|
| Cold compile peak memory (`-j1`) | **1.06 GB** |
| Cold compile peak memory (`-j2`) | **1.35 GB** |
| Cold compile time (`-j1` / `-j2`) | 203 s / 109 s |
| Dependency download | 376 MB |
| `target/` | 556 MB |
| Frontend `node_modules` + store | 228 MB |

**The most critical point: on a machine with 2 GB of memory, do not use `-j2`.**
The 1.35 GB compile peak plus the resident memory of Postgres / Caddy / Node will cause an OOM.
Therefore, `CARGO_JOBS` in `deploy-on-vps.sh` defaults to **1**, and you must configure swap as a fallback.

Side effect (actually a benefit): `-j1` uses only one core, so the other core can still serve requests during a release.

## Re-evaluation triggers

1. Release frequency becomes high enough that "compiling on the server" becomes a pain point.
2. You need to **build once and deploy to multiple machines** (for example, add a second VPS or run blue-green dual machines). Only then do the benefits of option 1 truly appear, and you must also pin the build image.
3. The server specs are so small that even `-j1` causes an OOM (in that case, the only options are to return to option 1 or move to a musl static build).
