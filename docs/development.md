# Local development guide

This guide starts from "only the tools are installed" and goes until you can sign in and write posts in the browser.
The following commands use Bash. The working directory is the repository root. Frontend commands are explicitly marked with `cd web`.
Production hosts use the [deployment guide](deployment.md). Do not run the Debian initialization script on a development machine.
Switch to `dev` before you start development. Commit subsequent changes to `dev`. Keep a linear history on all branches.
For the complete process of submitting and getting maintainer approval for a release, see the [contributing guide](../CONTRIBUTING.md).
Report security vulnerabilities privately according to the [security policy](../SECURITY.md). Do not disclose details in public issues, PRs, or comments.

## 1. Install and verify tools

| Tool | Requirement | Check |
|---|---|---|
| Rust | ≥ 1.94.1, including rustfmt/clippy | `cargo --version` |
| Node | ≥ 22.23.4, Node 22/24 LTS recommended | `node --version` |
| pnpm | 12.9.1 | `pnpm --version` |
| PostgreSQL | ≥ 16, **includes the server-side** initdb/pg_ctl, not just psql | `pg_config --version` |
| Native build | C toolchain, pkg-config, CMake | `cc --version`, `cmake --version` |
| Verification tools | Python ≥ 3.11, ripgrep, cargo-deny. Linux util-linux | `python3 --version`, `rg --version` |

Confirm the Node version in the current terminal, then install pnpm: `npm install --global pnpm@12.9.1`.
After switching Node versions, reopen the terminal. Run `pnpm exec node --version` in the `web` directory to confirm the version the frontend actually uses. System Node 20 does not meet this project's requirements.

On Arch / EndeavourOS, you can install:

```bash
sudo pacman -Syu --needed postgresql base-devel cmake pkgconf python ripgrep
```

On Debian / Ubuntu, install the build tools first. Then install a PostgreSQL server version ≥ 16.
The default database major version on Debian 12 does not meet the requirement. Use the [official PostgreSQL APT repository](https://www.postgresql.org/download/linux/debian/).
After you configure the repository by following the official steps, for example:

```bash
sudo apt install build-essential pkg-config cmake python3 ripgrep postgresql-18 postgresql-client-18
```

You do not need a Chinese extension or object storage locally to write posts. When the Chinese extension is missing, application tokenization is used.
You do not need Nginx locally; the same Axum listening port serves pages, the API, and public static assets. When you start with `pnpm dev`, development mode also accepts the HTTP loopback address of that port for comment verification. You can keep the external site address used to generate canonical URLs.

## 2. Start the project-specific database

Installing the package does not mean the service is running. Use the project script to avoid depending on the system socket, the system postgres account, or the default port 5432. Run it as the current regular user:

```bash
./scripts/dev-db.sh start
./scripts/dev-db.sh status
./scripts/dev-db.sh url
```

On success, it displays `local database sloray ready: 127.0.0.1:55432`.
`status` first checks the project cluster process. It then connects to the application database `sloray` over TCP as the development role and runs a query.
When ready, the exit code is 0, and standard output keeps the PostgreSQL version. When the cluster is not yet initialized, is stopped, or the application database connection fails, it returns non-zero and explains the reason on standard error. The standard output of `url` contains only the connection string with the random password. Paste it into the setup wizard. Do not commit or disclose it.
The script creates the UTF8 database automatically. You do not need to run `createdb sloray`.

| Item | Default |
|---|---|
| Address | `127.0.0.1:55432`, loopback TCP only |
| Role / database | `sloray` / `sloray` |
| Data directory | `.dev-cache/postgres/data/` |
| Log | `.dev-cache/postgres/postgres.log` |
| Password file | `.dev-cache/postgres/password`, 0600 |
| Private socket | `.dev-cache/postgres/socket/`, parent directory 0700 |

This is a development-only cluster, and the role has the administrative privileges to initialize the cluster. Production uses a restricted application role.
TCP uses a random password and scram-sha-256. The local socket is in a directory exclusive to the development user.
Repeated start reuses the existing cluster, port, and password. Data is retained after stop.

```bash
./scripts/dev-db.sh stop
./scripts/dev-db.sh start
```

If the default port is in use, specify another port on first start or after stopping:

```bash
SLORAY_DEV_DB_PORT=55433 ./scripts/dev-db.sh start
./scripts/dev-db.sh url
```

After changing the port, update the connection string in the `/setup` emergency channel or on the settings page after signing in.
`SLORAY_DEV_DB_DIR` selects another private directory; specify the same directory for every subsequent operation.
The server commands on Debian may not be in PATH. The script looks in `/usr/lib/postgresql/{18,17,16}/bin`.
On a machine with multiple versions, you can specify `PG_BIN=/usr/lib/postgresql/17/bin` and keep using the same major version afterward.
Upgrading the PostgreSQL major version requires migrating data; you cannot give the old directory directly to the new initdb/pg_ctl.

If you already have a system or remote database, you can skip the script. Make sure the connection string can actually connect and that the application role owns the target database and has permission to create tables. In this case, do not use the project's 55432 connection string for the system's 5432.

## 3. Start the site and initialize

Run from the repository root; `pnpm dev` in the `web/` directory also starts the same environment:

```bash
pnpm dev
```

The launcher reuses the frontend dependencies that match the lockfile, and runs `pnpm install --frozen-lockfile` only when dependencies are missing or the lockfile changes. It builds the page shell, browser assets, and the legacy render entry points used for parity fixtures into the development cache, then starts the Rust binary. It does not overwrite production build artifacts and does not run an Astro HTTP service. Node and pnpm are build-time tools here; the Rust binary renders Markdown itself, and the legacy entry path is accepted only for compatibility. After modifying the page shell or browser assets, restart `pnpm dev` to rebuild.

By default, it automatically starts or reuses the project's own PostgreSQL (`127.0.0.1:55432`, database `sloray`). When the configuration already points to another database, or a non-empty `SLORAY_DATABASE_URL` is explicitly specified through the process environment or the root `.env`, it keeps using the original connection and does not start the project database. For a first install, you can also use `SLORAY_DEV_DB_MODE=external pnpm dev` to skip the project database and then enter the external connection string in the wizard.
After the API's `/readyz` first returns HTTP 200, the script runs `sloray migrate up` with the same configuration and applies all pending migrations. After the migration succeeds, the script then starts the long-running worker. An existing development database therefore automatically gets the tables required by pages and themes, and repeated starts do not rebuild tables or overwrite posts, pages, or enabled themes.

Visit `http://127.0.0.1:4321/setup` for the first time and complete the initialization below. When the site is not configured or the database is temporarily unavailable, Axum still provides the setup or recovery wizard, and the script waits for the database to become ready. Open another terminal and use the **same configuration path** displayed by the script to read the setup token and the development database connection string:

```bash
SLORAY_CONFIG_FILE='<absolute configuration path shown by the launcher>' cargo run --locked --bin sloray -- setup-token
pnpm dev:db url
```

By default, the root `.dev-cache/runtime/config.json` is used. If only `web/.dev-cache/runtime/config.json`, previously created under `web`, exists, reuse it directly; do not copy the configuration or create a new site.
When both configurations exist, you must choose explicitly with `SLORAY_CONFIG_FILE`. An explicit relative path is resolved relative to the directory where the script is invoked. The API and worker share this absolute path, and Rust commands run from the repository root, so they also share the root `.env` override rules.

The launcher continuously probes the database that the API actually uses through `/readyz`, which also applies to external databases.
During startup it checks about once per second, and after first readiness about once every five seconds. The terminal logs only changes in probe status.
HTTP 503 prompts you to check the database or complete setup; connection timeouts and unexpected HTTP statuses are reported separately.
When the database recovers to 200, the launcher records readiness again. Each start runs the migration at most once and starts one worker.

The logs of `dev-start.sh` and `dev-db.sh` themselves are written to standard error, and each line contains a timestamp with time zone, level (`INFO`, `WARN`, `ERROR`), script name, and message. Raw output from dependency installation and build tools is also displayed in the terminal.
Raw output from Axum, migrations, and the worker is appended to their respective logs in `.dev-cache/dev/`, and new logs have 0600 permissions.
If the locked dependency installation or the build fails, no application services start. If the migration fails, the worker does not start, and this run's Axum process is stopped.
Ctrl+C stops all processes and subprocesses started by this run, including a migration in progress. If a service exits unexpectedly, the remaining processes also stop, and the log paths are shown.
If the port is in use, it refuses to start and does not terminate the old development terminal. Stop the old development process that occupies the port first, or choose another loopback port.
Exiting the application with Ctrl+C retains the project database, making restarts and test runs easier. Use `pnpm dev:db status` to check the status, `pnpm dev:db url` to get the connection string separately, and `pnpm dev:db stop` to stop the database. The connection string contains the local password and is not printed in the normal startup logs of `pnpm dev`. After you change database, S3, or CDN settings, run `pnpm dev` again so the worker rereads the configuration.

In the wizard, enter the token, connection string, administrator email/password, and site address `http://127.0.0.1:4321`. You can leave the media fields empty for now. After you submit, the application verifies the connection, runs migrations, creates the administrator, and saves the configuration. After that, the home page, `/admin/posts`, and `/readyz` should all be available. Always use the address displayed by the launcher, and do not mix sign-in cookies across localhost, 127.0.0.1, and other ports.

When debugging Axum separately, first run `pnpm --dir web run build`, then specify the full artifacts and configuration from the repository root. Running `serve` manually does not migrate automatically and does not start background tasks automatically.

```bash
export SLORAY_CONFIG_FILE="$PWD/.dev-cache/runtime/config.json"
export SLORAY_WEB_DIR="$PWD/web/dist"
cargo run --locked --bin sloray -- serve --bind 127.0.0.1:4321
```

When starting manually, run `sloray worker` and `sloray render-worker` with the same configuration. The former handles scheduled release, object deletion, and CDN cleanup; the latter runs the native render worker and generates Markdown artifacts. `--entry` is accepted only for compatibility with older scripts and is ignored.

## 4. Custom ports and configuration

The unified start script listens on only one loopback port. When you specify another port, the browser, setup wizard site address, and probe use the same address:

```bash
SLORAY_DEV_WEB_PORT=14321 pnpm dev
```

When `SLORAY_DEV_WEB_PORT` is not specified, an existing `SLORAY_DEV_API_PORT` can be used as the single-port configuration. The development port does not affect the production Nginx upstream or systemd instance name.

Configuration priority is default values → JSON → process environment variables. `serve`, `setup-token`, worker, and migrations must point to the same config.json. When running from another directory, prefer specifying an absolute path.
The default local private directory is under the Git-ignored `.dev-cache/`, avoiding permission issues with the default `/srv/sloray/shared/`.
Do not delete this directory to “fix startup.” It contains existing posts, accounts, connection strings, and tokens.

The root `.env.example` is an optional template. **The sloray root CLI automatically loads the .env in the current or parent directory** and does not override environment variables already present in the process. Copy and edit it to use it:

```bash
cp .env.example .env
# Edit .env; if you override the database address, enter the actual output of dev-db.sh url
```

Environment variables take precedence over setup wizard settings. A leftover SLORAY_DATABASE_URL in the process or an old .env can make changes to the connection string appear ineffective.
The `sloray:sloray@127.0.0.1:5432` example in the old template is not a credential that is created automatically. Remove that override or replace it with the actual value from `dev-db.sh url`. Restart the API/worker after making changes.
Database passwords and S3 keys do not need to be placed in the frontend build environment, and you must not use a `PUBLIC_` prefix that injects them into the browser.

## 5. Local verification

See [AGENTS.md](../AGENTS.md) for contribution gates. First start the development database as described above, and run `pnpm --dir web exec playwright install chromium` to install the audit browser. If Linux is missing browser system libraries, use `install --with-deps chromium`. The test database role must have permission to create databases.
Choose local verification based on the scope of your changes. Run full test suites, such as the complete browser regression, only when the repository owner explicitly requests them.
Use the following commands as needed:

```bash
python3 scripts/test-dev-db.py
python3 scripts/test-dev-start.py
cargo build --locked --bin sloray
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-dev-start.py
pnpm --dir web run build
node web/scripts/home-motion-browser.mjs
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-pages.py
```

For changes that involve authentication, sessions, comment verification, uploads, rendering, or dependencies, also check the results from CodeQL, Dependency Review, and Dependabot after pushing. Do not disable alerts or skip checks in place of fixing the issue.
For dependency changes, first use `cargo deny check` (or `./scripts/check-architecture.sh`) to confirm advisories, licenses, and sources, then update the lockfile according to [section 4 of AGENTS.md](../AGENTS.md#4-dependency-management).
See [SECURITY.md](../SECURITY.md) for how to report and disclose security issues.

When manually retesting guest comment latency, open a test post on the local test site in your everyday browser, and run the [comment timing script](../web/scripts/comment-timing-snippet.js) in a developer tools snippet. On the same device, browser, and network, submit as soon as the box opens and submit after filling it out normally; alternate between the two versions for comparison. For each run, record the actual input method and the time from opening to submission and from submission to form recovery.
If a verification box appears, also record when it becomes visible and when it gains focus. The script observes only the UI and timing. Record scores separately for the human retest, the automated browser flow, and the fixed corpus.

When the repository owner explicitly requests the complete browser regression or a full Lighthouse audit, run the corresponding command:

```bash
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" python3 scripts/smoke-browser.py
SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/lighthouse.py --profiles mobile desktop --minimum 90
```

`lighthouse.py` uses Lighthouse 13.6.0 and Playwright Chromium to audit the mobile and desktop pages of the production build in sequence.
Each report uses a new Axum process and a cold browser, with default network/CPU emulation preserved. Do not run builds or other browser tests at the same time.
The audit checklist includes the expanded state of search, in-article search, comments, single-image lightbox, gallery lightbox, gallery shooting information, friend links application form, page revisions, site owner avatar source, and theme footer link editing. Friend links review covers three lists: pending, included, and rejected. Full-page draft preview uses the editor's real authenticated POST request in an isolated proxy. The script clicks real entry points. It records `.state.json`, verifies the expanded state first, and then checks accessibility. In-article search also verifies the number of body matches. It creates Markdown with a cover, a gallery, five revisions, a page, comments, a site owner account, a theme, and media in an isolated database. It audits the real Admin through a session generated by a normal installation, and deletes the test database when finished. The contents of the development database are not changed.
`--theme /absolute/path/theme-package.json` enables the exported current theme in the test database. `--pages article post-edit themes` and `--profiles mobile --runs 3` retest key pages.
When you add a page or standalone state, update the page list in the script at the same time. The first run obtains the tool through `pnpm dlx`; you can also use `--lighthouse /absolute/path/lighthouse` to point to an installed version.
Raw HTML/JSON reports and `summary.json` are written to the ignored directory `.dev-cache/lighthouse/` by default.
The full audit checks Performance, Accessibility, Best Practices, and SEO against ≥90 for each page, each device, and each run; do not average the scores. Keep only the SEO exemption for login/installation entry points that intentionally set `noindex`. Save the raw scores and record the reason in `excluded_categories`. The other three categories must still be ≥90.
This exemption does not apply to other pages. If any applicable category has a low score, any of the four categories is missing a score, or the audit fails, the check does not pass.
For real 404s and the 303 from the old settings path, verify the status, body, or destination separately, and write the results to `response-checks.json`. Lighthouse scores correspond only to the actual target pages; do not fabricate category scores for error pages or old paths.
RSS, sitemap, API, and HTML fragments are not complete pages, so continue to use functional tests.

test-dev-db uses a temporary isolated cluster and stops it at the end; it does not modify the current development database.
test-dev-start uses a temporary directory, mock service processes, and a real HTTP/process group to verify first-time/existing dependency synchronization, shared configuration, waiting for the database/migrations, migration failure and interruption, installation entry with no configuration, Ctrl+C / process failure cleanup, port conflicts, and configuration ambiguity. It does not connect to the development database or object storage.
The native development regression uses a disposable database and checks real pages, Markdown, same-origin API, settings submission, automatic migration, and process cleanup on exit. The test user must be able to create databases. The project development role already has the permission.
See [verification records](verification.md) for other browsers, recovery tests, and actual output.
Page tests cover Admin permissions, CSRF, versions, release and withdrawal, navigation, sitemap, and preview sanitization. Browser tests cover media picker upload/reuse/clipboard, Markdown preview, and Admin page operations. See [Admin](admin.md) for usage instructions.
To retest only media and galleries, set `SLORAY_TEST_MEDIA=only` and run `scripts/smoke-browser.py`.

## 6. Common errors

| Symptom | Cause and resolution |
|---|---|
| createdb cannot find `/run/postgresql/.s.PGSQL.5432` | No service is available on the default socket. createdb does not start PostgreSQL. Run dev-db.sh start first, and use the TCP 55432 address output by url. If you use an existing service, first verify its actual address, port, and running state |
| `initdb` cannot be found | Only the client is installed, or the server bin is not in PATH. Install the PostgreSQL server and specify PG_BIN if necessary |
| `role "<current username>" does not exist` | If you do not specify a user, psql/createdb use the current system username. Use a full connection string or explicitly specify `-h/-p/-U` |
| `password authentication failed` | The wrong port/cluster or password was used. Get the dev-db.sh url again and check for environment variable overrides. Do not reinitialize an existing data directory |
| `address already in use` | The corresponding port is already in use by another process. Check existing services, or change the port as described in sections 2 and 4; do not terminate unknown processes |
| API is healthy but readyz=503 | Not initialized, the database is not started, or the connection string is incorrect. Open /setup or check the logs. healthz only proves the process is alive |
| Page/theme endpoints report missing tables after updating the code | The old development terminal did not run the new migrations. Stop the old terminal, rerun dev-start.sh, and wait for “database migration complete”. When starting manually, first run migrate up with the same configuration |
| Database migration failure is displayed at startup | Check .dev-cache/dev/migrate.log, fix the database permissions, connection, or migration errors, and restart. The script does not start the worker after a failure |
| Artifact upload succeeds but media is not yet available | Check the browser's manifest registration result, and verify the S3 endpoint, public bucket CORS, and artifact digest. Media registration does not wait for background transcoding |
| Axum has a listening port but pages return errors | Request `/readyz` and the actual page, check whether the complete `SLORAY_WEB_DIR` is used, and then check the Axum or render logs |

Frontend business unit regression: `cd web && pnpm run test` (Markdown sanitization/headings, media Markdown, diagnostic redaction, API/CSRF/retry, theme preview).
Renderer reference tests remain build-time Node checks: `pnpm --dir web run test:render` and `pnpm --dir web run test:embed`. For native-vs-legacy parity, build the binary and the reference web build, then run `python3 scripts/test-render-parity.py`.
The Chinese golden fixture for renderer parity and browser tests is `tests/fixtures/markdown-sample-zh.md`; `docs/markdown-sample.md` is the English sample. Keep the fixture byte-identical when you change the sample.
Real database theme verification: `SLORAY_TEST_DATABASE_URL=... python3 scripts/smoke-themes.py`.
Browser verification audits the layout and WCAG AA of public pages, the Admin, and the theme workbench at mobile, tablet, and desktop widths.

Isolation acceptance for the Dock, site identity, and homepage layout: `SLORAY_TEST_DATABASE_URL=... python3 scripts/smoke-experience.py`.
The full mobile/desktop interaction and accessibility audit continues to use `scripts/smoke-browser.py`, which generates screenshots for dark desktop, mobile collapsed, and expanded states.

Acceptance for Page Dock, dialogs, and icon migration: first run `cargo build --locked` and `cd web && pnpm run build`, then run `scripts/smoke-pages.py`, `scripts/smoke-migrations.py`, and `scripts/smoke-browser.py` with `SLORAY_TEST_DATABASE_URL` pointing to the test service. These scripts use separate temporary databases.
Browser regression covers persistent nodes/animation timeline, the 320px Dock, expanding search non-modally and pressing Enter to query, canceling and leaving with a comment draft, and Admin save/release/delete.
