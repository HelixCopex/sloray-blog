# AGENTS.md — contribution and governance guide

> This file contains **hard rules**, not suggestions.
> It applies to human contributors and AI coding agents. If it conflicts with another
> document, this file wins.
>
> The "why it is designed this way" narrative is in
> [`docs/architecture.md`](docs/architecture.md); individual decisions are in
> [`docs/adr/`](docs/adr/README.md). This file covers only **what you must do**.

## 0. What to read first

| If you want to | Read first |
|---|---|
| Change any code | Sections 1 and 2 of this file |
| Change the interface or a theme | [Interface separators](docs/themes.md#interface-separators) and [Controls and cards](docs/themes.md#controls-and-cards) |
| Start development, commit, or release | Section 5.4 and [`CONTRIBUTING.md`](CONTRIBUTING.md) |
| Add a dependency | Section 4 of this file |
| Report a vulnerability or change security configuration | [`SECURITY.md`](SECURITY.md) and section 1.5 |
| Change the database schema | [`docs/architecture.md`](docs/architecture.md) and the migration discipline in section 5.2 |
| Change the deployment flow | [`docs/deployment.md`](docs/deployment.md) |
| Overturn an existing decision | Write a new ADR that supersedes the old one; do not edit history |

---

## 1. Hard constraints (a change that violates these cannot merge)

### 1.1 No file may exceed 500 lines

This applies to `*.rs` and `*.sh`. **CI enforces it** (`scripts/check-architecture.sh`).

When a file is over the limit, **split it by responsibility**. Do not compress formatting,
merge lines, or delete comments to fit:

* Two or more section-level comment separators (`// ---- xxx ----`) in one file usually
  mean it is time to split.
* The usual split separates "render" from "handle". For example, under `routes/pages/`,
  split by page into `setup.rs` / `login.rs` / `settings.rs` and keep shared authentication
  helpers in `mod.rs`.

> Documentation (`*.md`) is exempt. Architecture explanations and technical manuals need a
> continuous narrative; splitting them into fragments makes them harder to read.

### 1.2 Crates split by function

Code must live in the crate responsible for it. **Dependencies point one way and must never
point back**:

```
config  ←  store  ←  auth  ←  setup  ←  web
   ↑                                        ↑
   └──────────── migration ─────────────────┘
                    ↑
              sloray (root binary, CLI)
```

| Crate | Responsibility | Allowed internal dependencies |
|---|---|---|
| `sloray-config` | Configuration: load, validate, write atomically | None |
| `sloray-store` | SeaORM entities and connection pool | `config` |
| `sloray-auth` | argon2id passwords, sessions, cookies | `store` |
| `sloray-setup` | Setup token, database probing, migration calls, systemd units | `config` `auth` `migration` |
| `sloray-captcha` | Comment CAPTCHA protocol, scoring, one-time tickets (added under 2.2) | None |
| `sloray-content` | Content domain: posts, tags, revisions, comments, search, and counters (added under 2.2) | `store` |
| `sloray-media` | Presigned uploads, object validation, derived images, object jobs (added under 2.2) | `config` `store` |
| `sloray-web` | Routing, HTML rendering, server startup, logging | All of the above |
| `sloray-migration` | Migration DDL | None |
| `sloray` (root) | CLI subcommand dispatch | All |

**Test**: if a crate needs to `use` a crate above it, the responsibility is in the wrong
place. `config` in particular must not depend on anything: it is the bottom layer, and a
back-reference immediately creates a cycle.

### 1.3 Dependency and license gates

`cargo deny check` must pass for everything (advisories / bans / licenses / sources). The
policy is in [`deny.toml`](deny.toml); details are in section 4. Known issues in current
dependencies and the decisions about them are recorded in
[`docs/known-issues.md`](docs/known-issues.md). Recording a known issue does not mean the
gate passed.

### 1.4 Other non-negotiable rules

* **`unsafe_code = "forbid"`**: every crate starts with `#![forbid(unsafe_code)]`.
* **No `*` version requirements and no git dependencies.** Dependencies may come only from
  the official crates.io index (enforced by `[sources]`).
* **No OpenSSL or native-tls.** Use rustls everywhere (enforced by `[bans]`).
* **A released migration is never changed.** Only append new migrations.
* **Secrets never enter the repository.** `api.env`, `config.json`, and `setup-token` are
  all in `.gitignore`.
* **Structural separators in the interface must be drawn with SVG or Canvas.** Do not use
  Unicode or ASCII characters such as `・` or `|` to separate navigation items, metadata, or
  footer links. Do not draw these characters with CSS pseudo-elements or with text inside
  graphics. Decorative graphics are hidden from the accessibility tree, and HTML expresses
  grouping and order. See [Interface separators](docs/themes.md#interface-separators).

### 1.5 Security features and vulnerability disclosure

* **Report security vulnerabilities privately as described in [`SECURITY.md`](SECURITY.md).**
  Do not disclose details of an unfixed vulnerability in a public issue, pull request,
  discussion, or comment.
* **Do not disable, delete, or weaken security checks.** This includes CodeQL code scanning,
  Dependency Review, Dependabot, OpenSSF Scorecard, secret scanning, and push protection.
* **When secret scanning blocks a commit, rotate the credential first.** Do not "solve" it
  with an allowlist, a skip, or a disabled switch.
* **Handle security alerts before a release.** If an alert is not handled for now, record
  the impact, reason, and review condition in [`docs/known-issues.md`](docs/known-issues.md),
  and disclose the actual gate result in the release notes.
* **Branch and tag rulesets are hosted settings.** Never disable linear history,
  force-push protection, or required checks just to let one change through. The
  administrator escape hatch is for repository recovery only, not for bypassing the release
  process.

---

## 2. Code architecture

### 2.1 Layering rules

```
routes/ (HTTP orchestration)  →  business crate  →  store  →  Postgres
```

* **The HTTP layer only orchestrates**: parse the request, call a business function,
  construct the response. Writing business rules in `routes/` is the most common form of
  rot.
* **`store` contains no business rules.** It knows only what the tables look like.
* **Do not serialize a SeaORM `Model` directly to the outside world.** That freezes the
  table structure into a public contract and can leak columns such as `password_hash`.
  Always expose a dedicated DTO.

### 2.2 When to add a crate

Add one only when **at least two** of these are true:

1. It has a stable, nameable set of responsibilities (not "miscellaneous").
2. Other crates would reuse it, but not all of them.
3. Its dependency set differs clearly from existing crates (for example, it brings in a
   heavy third-party library).
4. Splitting makes the dependency direction clearer rather than more tangled.

Otherwise, keep it as a module in an existing crate. **The number of crates is not a goal
in itself.**

---

## 3. Governance principles

### 3.1 Decisions must leave a record

Decisions that affect "how we change this later" (technology choices, abandoned
approaches, new dependency categories) require an ADR in `docs/adr/`, with consecutive
numbers, registered in `docs/adr/README.md`.

* Once accepted, an ADR is **not changed**. If you change your mind, write a new one and
  mark the old one `Superseded by ADR-XXXX`.
* Explain the **constraints and reasoning of the time**, not a list of benefits. The value
  of an ADR is that later readers can judge whether "this premise still holds".

### 3.2 Postgres is the only source of truth

Search indexes, caches, counters, and derived images are **derived data** and must be
rebuildable from Postgres.

* **Never dual-write.** When you need to sync to a second store, use an `outbox` table and a
  worker.
* Before introducing any new store, answer: "If it is lost, can we rebuild it?" If you
  cannot answer, you may not introduce it.

### 3.3 Processes are stateless

The `serve` process must not leave unrecoverable state on local disk. The **only current
exception** is the runtime configuration file `config.json`. It is deployment-time
configuration, not runtime state, and systemd grants write access to that one directory only
(`ReadWritePaths`). **Do not widen this opening.**

### 3.4 Failures must be reversible

* Write migrations to be **backward compatible** (see 5.2).
* Deployment scripts must be able to switch back to the previous version after a failure
  (`deploy/scripts/test-activate-release.sh` is its executable test).
* Destructive operations (dropping a column or a table) do not rely on `down` rollback;
  write a forward migration to repair the result.

---

## 4. Dependency management

### 4.1 Adding a dependency

1. **Ask whether you can avoid it.** This project already has many dependencies. If the
   standard library or an existing dependency can do the job, do not add one.
2. Before adding it, run `cargo deny check` to look for license or advisory problems.
3. Add it to `[workspace.dependencies]` and reference it from each crate with
   `.workspace = true`. **Do not hard-code a version in a single crate**, or the same
   library will appear in several versions.
4. If it introduces a new license, **update the `allow` list in `deny.toml` at the same
   time** and explain why in the pull request description.
5. A path dependency on an internal crate **must carry a `version`** that matches the
   workspace version. The cargo-deny wildcard rule treats a path-only dependency as
   unconstrained.

### 4.2 License policy

This project is distributed under **MIT**. Allowed:

* Permissive licenses: MIT / Apache-2.0 / BSD-2/3-Clause / ISC / Zlib / 0BSD / Unlicense /
  CC0-1.0 / Unicode-3.0 / CDLA-Permissive-2.0 / BSL-1.0
* **Weak copyleft: LGPL** (note that Rust usually links statically; confirm the obligations
  separately before adding an LGPL dependency).

**Rejected**: GPL / AGPL / SSPL and any strong copyleft.

### 4.3 Check commands

```bash
cargo deny check              # everything (includes advisories; needs network access to the RustSec database)
cargo deny check licenses     # licenses only
cargo deny check bans         # banned list and duplicate versions
```

When you temporarily waive an advisory, **you must write a `reason`** and explain in the
pull request when it will be removed.

---

## 5. Committing and review

### 5.1 Verification before committing

Run targeted tests and checks for day-to-day commits according to the scope of the change.
For documentation-only changes, check the content, references, and diff. **Run the full
local test suite only when the repository owner explicitly asks for it**; that includes
whole-workspace tests, the full browser regression, and a full Lighthouse audit. Remote CI
for a release follows section 5.4.

Choose checks for the scope of the change:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
./scripts/check-architecture.sh          # line limit + cargo deny
cd web && pnpm run check && pnpm run build
```

When the repository owner explicitly asks for a full Lighthouse audit, cover mobile and
desktop against the final production build, including public pages, the login/setup pages,
and every Admin page after a real sign-in. On every page, on every device, on every run,
**all four scores** — Performance, Accessibility, Best Practices, and SEO — **must be at
least 90**. The only retained score exemption is SEO on the login/setup page when its
intentional `noindex` is confirmed: SEO does not count toward the threshold, but you must
still keep the raw SEO score and explain why, and the other three scores must still be at
least 90. If any applicable score is below 90, is missing, or the audit fails, the audit
does not pass. Do not replace full compliance with an average, page sampling, a lower
threshold, or a wider exemption.

Run the following from the repository root (for database and browser preparation, see
[`docs/development.md`](docs/development.md#5-local-verification)):

```bash
cargo build --locked --bin sloray
pnpm --dir web run build
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90
```

When you add a page or a distinct page state, maintain the audit list in
`scripts/lighthouse.py`. A full audit does not use `--pages` to narrow its scope. Keep the
cold cache and the default network and CPU throttling, save the per-page HTML/JSON reports
and the summary, and record the tool version, page coverage, and every result. Responses for
which Lighthouse does not provide a category score, such as 404 and redirects, must be
verified separately for status, body, or target. Do not turn them into 200 or use the
target page's score. Keep functional tests for RSS, sitemap, the API, and HTML fragments.
Do not remove an intentional `noindex` to gain a score. List the login/setup page under the
SEO exemption above, and report any other low score as a failure.

When a change touches the database or deployment, also run:

```bash
deploy/scripts/test-activate-release.sh  # release switch and rollback
```

**"I ran it locally" must mean you actually ran it.** When you report a result, include the
actual output. Do not say "it should be fine" from memory.

For security-related changes, also check the CodeQL, Dependency Review, and Dependabot
results on the push and pull request. A failing check must not pass by disabling alerts,
skipping checks, or relaxing permissions. If you cannot fix it, record the reason in
[`docs/known-issues.md`](docs/known-issues.md) and state the actual result in the commit
description.

### 5.2 Two-phase migration discipline (expand / contract)

A rollback reverts the binary; it **does not revert the database schema**. Migrations must
therefore be backward compatible:

| Phase | What to do | Example |
|---|---|---|
| expand | Add only; change and delete nothing | Add a nullable column, add an index |
| switch | New code starts reading and writing the new structure | The application starts writing the new column |
| contract | After it is confirmed stable, remove the old structure in the next version | Drop the deprecated column |

A typical violation: ship a migration that drops an old column → the release fails → roll
back the binary → **the old code immediately returns 500** because the column is gone.

### 5.3 When to write an ADR

* You introduce or remove a **dependency category** (cache, message queue, search engine,
  and so on).
* You change where **authoritative data** lives.
* You change the **deployment topology** (instance count, process boundary, reverse proxy
  strategy).
* You overturn the conclusion of an existing ADR.
* Any decision that would be expensive to reverse later.

Small changes (adding an endpoint, fixing a bug, refactoring a file) do not need an ADR.

### 5.4 Branches, linear history, and releases

* **Commit day-to-day development changes to `dev`.** Human contributors and AI agents both
  follow this rule. Create temporary work branches from `dev` and integrate them back into
  `dev` with linear history.
* **Every branch must keep linear history.** Merge commits are not allowed. Integrate with
  `git merge --ff-only`; never rewrite shared `dev` / `main` history or force-push it.
* **Fast-forward `main` from `dev` once per version.** Direct development commits,
  standalone fixes, cherry-picks, squash merges, and rebase merges are not accepted. The
  release SHA must stay unchanged.
* **The project maintainer (repository owner) decides whether to bump the version, which
  version to use, and whether to release.** CI, scripts, and AI agents must not bump the
  version, create release tags, or advance `main` on their own.
* **The complete eight checks run only on a push to `main` and on manual
  `workflow_dispatch`. Packaging and signing run only on a push to `main` in this
  repository.** A push to `dev` runs only the jobs selected by changed paths; a
  documentation-only change runs only the lightweight documentation check. Partial checks
  on `dev` do not replace the full CI on `main`.
* After the approved version change is committed to `dev`, fast-forward it to `main`, and
  **every job in the full push CI on `main` must succeed**. Failed, cancelled, or unrun jobs
  do not count as passing. A success on an older commit or a pull request does not
  substitute.
* Record the approved version and SHA first, advance `main` once with `--ff-only`, push as
  described in the contributing guide, and then record the successful main CI run for that
  SHA. Stop the release if the fast-forward is impossible, if main CI does not fully
  succeed, or if the maintainer has not decided to release.
* The hosted `dev` / `main` / `v*` rulesets match this section: linear history, no
  force-push or deletion, `main` updated only by maintainers, and tags immutable after
  creation. These settings do not recover automatically from repository files. The
  administrator escape hatch is for repository recovery only and does not replace the normal
  release process.

For detailed steps, see [`CONTRIBUTING.md`](CONTRIBUTING.md). For the decision, see
[ADR-0019](docs/adr/0019-linear-history-and-dev-releases.md).

---

## 6. Quick reference

```bash
# Start the service (it starts unconfigured; open /setup in a browser to initialize)
cargo run --bin sloray -- serve
cargo run --bin sloray -- setup-token

# Migrations
cargo run --bin sloray -- migrate up|down|status|fresh

# systemd units (cargo install scenario)
cargo run --bin sloray -- systemd print
sudo cargo run --bin sloray -- systemd install

# All gates
./scripts/check-architecture.sh
```

| Looking for | Go to |
|---|---|
| Architecture and tradeoffs | `docs/architecture.md` |
| Development, contribution, branch, and release rules | `CONTRIBUTING.md` |
| Deployment steps | `docs/deployment.md` |
| Chinese search design | `docs/search.md` |
| Media and object storage | `docs/media.md` |
| Why a decision was made | `docs/adr/` |
| Dependency compliance policy | `deny.toml` |
| Known issues and decisions | `docs/known-issues.md` |
| Security policy and vulnerability reporting | `SECURITY.md` |
