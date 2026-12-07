# Security policy

SloRAY (Chinese name 静缐博客) is a single-operator self-hosted blog framework. We take
security seriously and welcome responsible reports. This file describes the supported
versions, how to report privately, the checks enabled in the repository, and the boundaries
that operators must hold themselves.

## Supported versions

Security fixes are maintained only for:

- The latest release tag (the current `v*` tag on `main`; see Releases)
- The latest commit on `dev` (the next version)

Older releases do not receive separate security backports. After a report, we first confirm
whether the issue still reproduces on the latest release and on `dev`. If it does, we fix it
on `dev` first and ship it through the normal release process.

## Report a vulnerability privately

**Do not disclose details of an unfixed vulnerability in a public issue, pull request,
comment, or discussion.**

The preferred channel is GitHub private vulnerability reporting:

<https://github.com/HelixCopex/sloray-blog/security/advisories/new>

You can also email `i@sloray.com` with a subject that starts with `[SloRAY security]`. Do
not include real user data, production keys, or sensitive information about other people's
sites. If necessary, describe the situation first and we will provide a safer channel.

To help us triage quickly, include as much of the following as you can:

- The affected version or commit and the deployment method (local development, manual
  Debian deployment, or SV1 automated deployment)
- The browser, database, and object storage configuration relevant to the issue (redact
  credentials)
- Reproduction steps, actual impact, and a minimal proof of concept
- Whether the issue is already public and whether any mitigation is available

## Response and disclosure

- We acknowledge receipt within 3 business days. For complex issues, we explain what
  additional information we need.
- We fix severe issues as soon as possible. For ordinary issues, we provide a fix or
  mitigation plan within 30 days and share progress when it changes.
- After a fix lands on `dev` and passes the full CI, we release it to `main` with the
  version approved by the maintainer.
- After the fix is released, we credit the reporter in the GitHub Security Advisory with
  their consent (anonymously if preferred). Do not disclose details before we release the
  fix.
- This project does not offer a bug bounty.

## In scope

The following classes are in scope for this project (examples, not an exhaustive list):

- Bypassing authentication, sessions, cookies, CSRF, Origin, or forwarded-header checks
- Bypassing comment CAPTCHA (FCaptcha) scoring or one-time tickets; forging GitHub email
  verification
- Stored or reflected XSS, Markdown rendering or sandbox escape, comment content injection
- SQL injection, path traversal, template injection, server-side request forgery (SSRF)
- Privilege escalation or arbitrary writes in media upload, object storage presigning,
  derived images, or object deletion
- Privilege escalation in Admin features such as settings, themes, standalone pages,
  friend links, and accounts
- Secret disclosure: `api.env`, `config.json`, setup tokens, OAuth/S3/CDN credentials, and
  session cookies
- Code execution, supply chain, or privilege escalation issues in the release process and
  deployment scripts
- Known vulnerabilities in direct dependencies of this project that are exploitable in the
  locked version
- Other issues that expose reader or site-owner privacy

## Out of scope

- Attacks that require physical access to the device, a malicious browser extension, a
  malicious input method, or an already compromised terminal
- Social engineering, phishing, or attacks on maintainers or hosting platforms
- Raw scanner output, or alerts without a proof of concept or an explanation of impact
- A missing security header with no exploitable impact
- Issues caused by operator misconfiguration, such as exposing the Admin console to an
  untrusted network, using weak passwords, or making an object storage bucket public
- Dependency issues already tracked by Dependabot or a RustSec advisory where the current
  version is not affected
- Load testing, denial of service, comment spam, or junk content. Rate-limit improvement
  suggestions are welcome, but they are not handled under this policy
- Content published by the site owner or third-party links

## Automated security checks in the repository

- **CodeQL code scanning** covers Rust, JavaScript/TypeScript, and GitHub Actions. It
  analyzes on pull requests, on pushes to `dev`/`main`, and on a weekly schedule
  (`.github/workflows/codeql.yml`). Results appear under Security → Code scanning on GitHub.
- **Dependency review** fails a pull request that introduces a dependency with a known
  vulnerability, or a license that does not match the `deny.toml` policy
  (`.github/workflows/dependency-review.yml`).
- **Dependabot** checks Cargo, pnpm (`web/`), and GitHub Actions updates weekly according
  to `.github/dependabot.yml`. Dependabot alerts and security updates are enabled.
- **Secret scanning and push protection** block commits that contain supported secret
  formats. Validity checks and non-provider patterns are GitHub Secret Protection features
  that follow the repository's current plan.
- **Dependency compliance gate**: CI and local development share
  `./scripts/check-architecture.sh`, whose `cargo deny check` verifies security advisories,
  licenses, sources, and banned dependencies ([deny.toml](deny.toml)).
- **OpenSSF Scorecard** evaluates supply-chain practices such as branch protection, token
  permissions, and dependency updates weekly, and uploads SARIF
  (`.github/workflows/scorecard.yml`).
- **Release provenance**: GitHub Actions builds release packages and generates SLSA
  provenance. The deployment side verifies the source and digest before installation.
- **Branch and tag rules**: `dev`/`main` require linear history and forbid force-pushes and
  deletion. Only maintainers may update `main`, and the full CI triggered by a push to
  `main` is the release gate. `v*` release tags cannot be rewritten or deleted after they
  are created.
- **Least-privilege Actions**: workflows declare `permissions` per job. The release,
  deployment, and signing workflows pin actions to commit SHAs.

If you find that one of these checks is broken, bypassable, or misconfigured, report it
through the private reporting process as well.

## Harden your deployment

Automated checks do not replace a correct deployment. At minimum:

- Serve the whole site over HTTPS and do not expose the Admin console to an untrusted
  network. Use the Nginx template from the repository and keep the Origin and
  forwarded-header checks.
- Protect `/etc/sloray/api.env`, `/srv/sloray/shared/config.json`, `setup-token`, and the
  object storage, OAuth, and CDN credentials. Do not paste them into public logs or issues.
- Bind the database to the loopback address only and keep the application role at least
  privilege. Verify recoverability regularly according to
  [Backup and restore](docs/backup.md).
- Stay up to date: follow the latest release tag and read the
  [deployment guide](docs/deployment.md) before upgrading.
- Install only release packages from this project's Releases, or build from trusted source
  yourself.
- Check cookies, CSRF, rate limits, and reverse proxy configuration against the
  [security section of the architecture description](docs/architecture.md#6-security-and-configuration).

## Known issues and dependency policy

Known dependency issues that are not yet fixed are recorded in
[Known issues](docs/known-issues.md). Recording an issue does not mean the security gate
passed; the actual check result is what counts before a release. For dependency intake and
license policy, see section 4 of [AGENTS.md](AGENTS.md) and [deny.toml](deny.toml).

## Security testing boundaries

We welcome security testing against **your own instance** or a local development
environment. Do not test other people's sites without authorization. Do not access, modify,
or publish other people's data. Do not run denial-of-service, destructive operations, or
large-scale automated scanning. If you encounter real user data during testing, stop
immediately and describe it in your report. We will not pursue legal action against
researchers who act in good faith, with restraint, and within this file.

## Related documentation

- [Architecture §6 Security and configuration](docs/architecture.md#6-security-and-configuration)
- [Deployment guide](docs/deployment.md)
- [Backup and restore](docs/backup.md)
- [Contributing guide](CONTRIBUTING.md)
- [Known issues](docs/known-issues.md)
