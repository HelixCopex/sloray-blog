# Deployment manual

The target environment is Debian 12/13. Nginx or OpenResty provides TLS, public static files, and dynamic request forwarding. Two Axum instances serve both web pages and the API concurrently. Postgres stores business state, and the public object storage bucket stores media artifacts. Formal SV1 releases are built by Actions and delivered over SSH. Other hosts can compile on the target machine or install offline. See [ADR-0074](adr/0074-axum-only-and-single-media-bucket.md) for the topology.

Use the [Development guide](development.md) for local running and troubleshooting. The sudo, system service, firewall, and `/srv/sloray` operations in this manual apply only to prepared Debian target hosts. Complete the first deployment in the following order. After confirming each step, proceed to the next:

| Step | Completion marker |
|---|---|
| Host initialization and database | Tool versions meet the requirements. The actual Postgres port is reachable, and the application role owns the database |
| Build and activate the first release | `/healthz` returns 200 on both Axum loopback instances, and `/setup` is reachable |
| SSH tunnel or configured HTTPS wizard | Create an administrator and save the configuration; readyz returns 200 on both APIs |
| Nginx domain and TLS | nginx -t succeeds; the home page, sign-in, and API are available over HTTPS |
| Worker and backup | The timer is healthy, and scheduled publishing/media tasks can complete. The backup and restore paths have passed acceptance |

Before first-time initialization, readyz=503 is the normal state. Do not use healthz=200 as a substitute for database readiness.

## 1. Initialize the host

Manual source builds require Rust ≥ 1.94.1, Node ≥ 22.23.4, pnpm 12.9.1, and Postgres ≥ 16. Node and pnpm are build-time tools for the Astro page shell and browser assets; the signed release package does not need Node at runtime. On a 2 vCPU / 2 GB host, use `CARGO_JOBS=1` and enable at least 2 GB of swap. The build includes the object storage SDK and image libraries. The old skeleton's memory and time usage do not represent the current release. Reserve at least 10 GB of free disk space. Source code, Cargo cache, and frontend dependencies do not go into the version directory.

```bash
scp -r deploy/scripts root@<vps>:/tmp/sloray-scripts
ssh root@<vps>
sudo /tmp/sloray-scripts/provision-debian.sh
swapon --show
ufw status
```

The initialization script installs system packages, Postgres, Rust, Node, pnpm, and Nginx, and creates the `sloray` system user and database. The firewall allows only ports 22/80/443. Axum production instances always listen on loopback addresses. The database connection string is written to `/etc/sloray/api.env` (0640 root:sloray); complete the remaining configuration through the browser wizard. Re-running does not change existing passwords or connection strings. If a role with the same name exists but api.env is missing, the script refuses to take over automatically; operations must configure credentials first. Service units always use the sloray user. The deployment script does not install a second reverse proxy.

The initialization script verifies pinned digests for the Rustup installer and the pnpm archive. When a compliant `/usr/bin/node` is missing, the script verifies the NodeSource signing key on amd64 and arm64, then installs Node 22 from the signed apt repository. If a legacy `nodesource.list` is present, the script keeps the existing configuration and stops that step; operations must review and migrate the configuration first. On other architectures, you can install a compliant `/usr/bin/node` and pnpm 12.9.1 in advance. If upstream rotates the key, verify the new fingerprint before updating the script.

The script targets Debian. Isolated local testing is not equivalent to having run initialization on a real Debian VPS.

## 2. Database

The database role must own the application database, and authentication uses scram-sha-256. Installing a database client or running createdb does not start the database service. After initialization, first confirm the instance:

```bash
pg_lsclusters
pg_isready -h 127.0.0.1 -p 5432
sudo -u postgres psql -p 5432 -d postgres -c 'SHOW server_version;'
sudo -u postgres psql -p 5432 -d postgres -c 'SHOW config_file;'
sudo -u postgres psql -p 5432 -d postgres -c "SELECT datname, pg_get_userbyid(datdba) AS owner FROM pg_database WHERE datname='sloray';"
```

The table should show an online cluster, the actual version ≥16, and owner=sloray for the sloray database. On machines with multiple clusters, use the actual major version, cluster name, and port from pg_lsclusters. The 5432 above is the default. For example, if 17/main is down, run `sudo pg_ctlcluster 17 main start` and then check the logs. The summary unit for `systemctl status postgresql` may show active (exited); you still need to confirm the specific cluster. The connection string port in `/etc/sloray/api.env` must match the target instance. Existing configuration is not changed automatically on re-run. Do not run bare createdb to guess the default role or instance, and do not use development scripts to manage production data.

Adjust the configuration based on the actual path from SHOW config_file; do not apply the 17/main path to other major versions. Adjust parameters for the host's memory; do not apply server parameters directly. On a 2 GB host, start with `shared_buffers=384MB`, `work_mem=8MB`, and `max_connections=50`. The two API connection pools default to at most 10 connections each.

```bash
sudo /tmp/sloray-scripts/install-pg-jieba.sh
sudo -u postgres psql -d sloray -tAc \
  "SELECT to_tsvector('jiebacfg','分布式博客的架构设计');"
```

The extension is optional; if installed, you must confirm that Chinese is tokenized. If no extension is available, migrations automatically use application tokenization; see [search.md](search.md). Do not change the global `default_text_search_config`. Migrations do not run during a normal `serve` startup. The wizard or release process runs migrations separately and uses an advisory lock.

## 3. First build and release

Production deployments use a version tag approved by a maintainer. That version must have been fast-forwarded from `dev` to `main` and must have passed the full `main` CI for the same commit; for steps, see [Contributing guide](../CONTRIBUTING.md). Sites with SV1 installed use [automatic deployment](#9-sv1-automated-deployment). The commands in this section are for manual installation. Replace `<approved version number>` in the following example with the actual approved version, without `v`.

```bash
sudo git clone --branch main <repo> /srv/sloray/src
sudo CARGO_JOBS=1 /srv/sloray/src/deploy/scripts/deploy-on-vps.sh 'v<approved version number>'
```

Before deployment, confirm the source code is a committed version; the release script rejects dirty directories. For a source build, confirm `node --version` is ≥22.23.4 and `pnpm --version` is 12.9.1. The PATH under sudo may differ from the login terminal. The Rust prepared by the initialization script is in `/usr/local/cargo/bin`, and the release script uses it explicitly. The Astro build generates the web page shell and browser assets. The signed package renders Markdown in the `sloray` binary itself and does not require Node, `node_modules`, or a Node HTTP service at runtime. Installing a signed package therefore needs no `NODE_BIN`; that variable has been removed. Rolling back to a signed `v1.0.0` or `v1.1.x` package still needs Node, because those packages spawn the legacy renderer.

The build uses the Rust lock file and the pnpm frozen lockfile. `activate-release.sh` validates the artifact, refuses to overwrite an existing version, atomically switches `current`, and restarts Axum instances one by one after migration. On the first run without database configuration, it skips migration and makes the wizard available after confirming process liveness with `/healthz`. Specifying a source ref uses a detached checkout. staging must be directly under the release root directory; it cannot be a reserved directory or a symbolic link.

```
/srv/sloray/
├── current -> releases/<version>
├── previous -> releases/<replaced version>     # Does not exist on first installation
├── releases/<version>/{bin,web/dist,deploy,docs}
├── src/                  # Source code, target, node_modules
└── shared/               # 0700 sloray:sloray
    ├── config.json       # 0600; runtime configuration
    └── setup-token       # 0600; deployment credentials
/etc/sloray/api.env        # Optional operations overrides, 0640 root:sloray
```

systemd units reference the stable `current` path. If a release fails, it restores the symlink and old units, reloads systemd, and starts the old services. If the first release fails, it stops the new services. worker.service/timer is installed with each version. Before migration, pause the timer and the running worker; resume them after success or rollback. Normally use activate-release.sh; do not call rollout.sh separately.
The database schema does not roll back, so all release migrations must follow expand / contract.
Migration 17 adds a nullable personal website field to comments. After rollback, the old API can continue to read and write comments in the old format. A new form that has not yet been closed receives a 422 when it submits a comment containing a URL. You can retry drafts after restoring the new version.
Migration 18 registers all existing tag addresses. The old application can still read and write tags at the original addresses, and original tags saved during rollback are also registered. After you re-enable the new version, custom addresses and all past address changes continue to take effect.

## 4. Setup wizard

```bash
sudo -u sloray /srv/sloray/current/bin/sloray setup-token
```

This command uses the default `/srv/sloray/shared/config.json`. For deployments with a custom root directory, explicitly use `--config <actual shared/config.json path>`, consistent with the service's EnvironmentFile and unit path. The Rust CLI loads .env from the current directory or a parent directory but does not automatically read `/etc/sloray/api.env`. The systemd EnvironmentFile injects operations configuration into the service; existing environment variables take precedence. The production release directory does not contain a development .env. When copying the connection string, obtain the actual value from the restricted environment file; do not copy the example password.

The host exposes only the proxy port; you cannot access `http://<vps>:8080` directly. If TLS/domain is not yet configured, establish an SSH tunnel from your local machine:

```bash
ssh -L 18080:127.0.0.1:8080 <user>@<vps>
# Open http://127.0.0.1:18080/setup in your browser
```

Fill in the token, database connection string, administrator, and site address. The database/role must already exist; the wizard creates the tables. When a database connection string exists but no administrator exists yet, the wizard remains available. You can leave S3 blank for now. When you enable media, configure the public bucket and domain in `/admin/settings`, and configure upload CORS on the public bucket. For sites that already have dual buckets, upgrade in stages; see [Configuration and switchover steps](media.md#upgrade-from-dual-buckets).

Configuration and the connection pool switch over together after validation and a successful write to disk, and the other instance periodically reads the shared configuration. If the database is unreachable at startup, the service retries the connection. Unconfigured `/healthz` returns 200, and `/readyz` returns 503. After normal initialization, the wizard closes. The retained token is accepted only when the site is uninitialized or the database is unreachable. Run `setup-token --rotate` to rotate it; this works even if config.json is corrupted. Corrupted JSON itself prevents serve from starting; keep a copy and repair the file first. If the database is temporarily unreachable, you can use the wizard to recover. Site canonical, RSS, sitemap, and 404 read runtime settings. You maintain pages in Admin.

Environment variables take precedence over the configuration file, and operational overrides and Admin settings should remain consistent. After you remove the outdated `api.env` override, restart the service. `SLORAY_S3_ENDPOINT`, `SLORAY_S3_REGION`, `SLORAY_S3_ACCESS_KEY_ID`, and `SLORAY_S3_SECRET_ACCESS_KEY` map to the S3 configuration. Use `SLORAY_MEDIA_PUBLIC_BUCKET` and `SLORAY_MEDIA_PUBLIC_BASE_URL` for the bucket and public base URL.

## 5. Nginx and TLS

Certificate issuance and renewal use the target host's existing ACME/TLS process. The repository provides `deploy/nginx/sloray.conf`, loaded in the `http` context. After you replace the domain and certificate paths in it, run:

```bash
sudo install -m 0644 /srv/sloray/src/deploy/nginx/sloray.conf /etc/nginx/sites-available/sloray
sudo ln -s /etc/nginx/sites-available/sloray /etc/nginx/sites-enabled/sloray
sudo nginx -t
sudo systemctl reload nginx
curl -f https://blog.example.com/healthz
curl -f https://blog.example.com/readyz
```

If a sites-enabled file with the same name already exists, confirm that it points to the current configuration before reloading; do not create the link again. The redirect from HTTP to HTTPS should preserve the path and query string. After you complete TLS, the runtime site address should be the actual `https://<domain>`, and sign in again to use Secure cookies.

All dynamic requests go to Axum. Nginx overrides `X-Real-IP` and the forwarded protocol, passes the actual `Host` (including the port), and clears the client's `X-Forwarded-Host` and `X-Forwarded-Port`. Axum trusts these headers from loopback connections and validates the Origin of HTTPS forms. The media domain points directly to object storage/CDN, and media bytes do not pass through the site proxy or API.

Open source Nginx uses passive failure detection. For GET/HEAD, it can try another instance on connection failure and 502/503/504. `non_idempotent` is not enabled, so POST/PATCH requests that have already been sent are not automatically replayed. Therefore, restart instances one at a time to reduce interruptions, but this does not guarantee zero failures for all write requests.

Dynamic responses are not cached at the Nginx layer by default. Public read-only responses return `public, no-cache` and a strong `ETag` to anonymous requests; repeat visits return `304`. The in-process cache is keyed by `content_epoch` and invalidated on write ([ADR-0075](adr/0075-content-epoch-page-cache.md)). Admin, probe, error, and degraded responses use `no-store`. Nginx or OpenResty serves files directly from the public allowlist, reads hashed assets from `current/web/dist/client/_astro`, and falls back to the same subtree under `previous` when they are missing. Successful responses and `304` include `immutable`; when neither generation has the file, the server returns a real `404` with `no-store`. RSS and sitemap are served by Axum. If you enable CDN dynamic caching, you must also verify purge for release, modification, retraction, and deletion. Application releases do not overwrite the host's proxy configuration or TLS certificates. For settings fields, see the [Settings guide](settings.md).

### Comment authentication and upgrading from older versions

1. In Admin **Settings** (设置), enter the public site URL that browsers actually use. The site's API validates this Origin for FCaptcha. The site provides the script locally; no additional CAPTCHA service or key is required.
2. In Admin **Settings** (设置) → **GitHub comment authentication** (GitHub 评论认证), copy the callback URL, then open **Create GitHub OAuth App** (创建 GitHub OAuth App). For Homepage URL, enter the site's public address. For Authorization callback URL, paste the complete address you just copied. Enter the Client ID and Client Secret provided by GitHub in Admin, save them, then open the post comment box and select **Verify email via GitHub** (通过 GitHub 验证邮箱). Credentials saved in Admin hot reload with the shared configuration. For existing deployments that configure both `SLORAY_GITHUB_CLIENT_ID` and `SLORAY_GITHUB_CLIENT_SECRET` in `/etc/sloray/api.env`, the full credential pair in the environment variables takes precedence. When you switch to managing them in Admin, remove both variables and restart the API. Guests can still comment when OAuth credentials are missing. Authorization requests only `user:email`; the reader session lasts 15 minutes, and the access token is used only for this authorization lookup. [GitHub OAuth flow](https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps)
3. Synchronize the new proxy configuration to ensure that OAuth callbacks do not log query parameters and are not automatically replayed. For sites earlier than `v1.0.0`, first complete the comment read-side migration according to the corresponding legacy version manual.
4. The migration adds columns, referencing tables, and triggers for compatibility with legacy writes. To roll back the application, use the old release directory and keep the migrated database. Old replies that were hidden before the upgrade because an ancestor was hidden move to pending review; you can handle them one by one on the review screen.
5. The existing worker fetches comment avatars for guests, GitHub readers, and site owners who use automatic matching. For email avatars, it tries `cn.cravatar.com`, then `q1.qlogo.cn` for numeric QQ email addresses (including the redirect target `thirdqq.qlogo.cn`). For GitHub-authenticated comments, it first tries `avatars.githubusercontent.com`; if unreachable, it continues with email avatars. When a third-party request fails, readers see the first character of the nickname. Email addresses, authorization tickets, and OAuth secrets do not appear in the public comment API. When a site owner specifies an avatar source on the account screen, the API fetches the image from the selected origin before saving. GitHub username lookups also require access to `github.com`. After a successful save, the site serves a cached WebP.

## 6. Subsequent releases, rollback, and offline installation

```bash
sudo CARGO_JOBS=1 /srv/sloray/src/deploy/scripts/deploy-on-vps.sh 'v<approved version number>'
sudo /srv/sloray/src/deploy/scripts/install-release.sh /tmp/sloray-linux-amd64.tar.gz
```

`rollout.sh` uses a temporary systemd unit to read the same EnvironmentFile as Axum and runs one migration with an advisory lock. It waits for 8080 to become ready before restarting 8081. For a first installation that is not yet configured, it checks `/healthz`; for a configured release, it checks `/readyz`. The worker timer and the native render worker are restored with the deployment.

Migration discipline: add only nullable columns/indexes → switch to the new code → remove the old structures in the next stable release. Do not delete old columns in the same release and rely on `down` to recover.

`cargo install --path . --root /usr/local` installs only the Rust binary. To have a complete site, you still need to prepare frontend build artifacts, Nginx configuration, the service user, and shared directories. `sloray systemd print` lets you inspect the embedded template first. `install --no-enable --dir <path>` can render only files into an isolated directory. Before you use normal `systemd install`, complete host initialization.

## 7. Backup and recovery

`pg_dump -Fc` is a logical full backup and does not provide PITR on its own. If you need PITR, use pgBackRest or continuous WAL archiving, and record recovery point verification. `backup-postgres.sh` handles the logical dump, TOC readability check, SHA-256, upload, and retention cleanup. If the remote fails, it keeps the old backup. For complete steps and the PITR rehearsal, see [backup.md](backup.md). The backup account and object storage credentials use the host's restricted environment file, and backup files are accessible only to administrators. The public media bucket is also in scope for site recovery; synchronize it to a restricted off-host location according to [artifact backup steps](backup.md#public-media-artifacts).

Run a recovery rehearsal every quarter on a separate database. Do not run `migrate fresh` against the production database. `pg_restore --list` only proves that the TOC is readable; it does not prove that all data can be recovered.

## 8. Verification and troubleshooting

```bash
systemctl status sloray@8080 sloray@8081 sloray-render sloray-worker.timer nginx
journalctl -u sloray@8080 -f
sudo nginx -t
curl -f http://127.0.0.1:8080/healthz
curl -f http://127.0.0.1:8080/readyz
```

Check database issues in this order: cluster → address/port → role/password → application environment override:

```bash
pg_lsclusters
pg_isready -h 127.0.0.1 -p 5432
systemctl status postgresql@17-main
journalctl -u postgresql@17-main -n 50
```

Replace the example 17-main with the actual cluster. If `/run/postgresql/.s.PGSQL.5432` is missing, first confirm whether you started the correct cluster or whether it uses TCP/another port. Do not rebuild an existing database. If the connection is normal but the application is still not ready, check the API logs and any old SLORAY_DATABASE_URL override in `/etc/sloray/api.env`. Environment variables take precedence over config.json. Do not paste logs or configuration containing credentials publicly.

Full local gate:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
./scripts/check-architecture.sh
cd web && pnpm run api:check && pnpm run check && pnpm run build
```

Deployment and end-to-end tests:

```bash
deploy/scripts/test-activate-release.sh
deploy/scripts/test-finalize-release.sh
deploy/scripts/test-rollout.sh
python3 deploy/scripts/test-release-package.py
deploy/scripts/test-backup.sh
python3 scripts/test-nginx-native.py
python3 scripts/test-render-parity.py
SLORAY_TEST_DATABASE_URL=postgres://... python3 scripts/smoke-setup.py
```

The Nginx tests use temporary TLS certificates and loopback ports to verify real traffic splitting, header override, and failover. The setup test creates and drops a dedicated database on every run to verify concurrent tokens, concurrent initialization, configuration permissions, and synchronization between two API instances. The render parity test builds the Rust binary and the reference web build, then compares the native and legacy renderer output. The finalize-release test checks the package's render profile and version stamps. CI uses the same commands.

Before release, you must also verify initialization, the systemd sandbox, certificate renewal, Chinese extensions, and actual object storage permissions on the target Debian host. Isolated tests do not replace these external environment verifications.

Other real-database verification commands and their actual output are collected in [verification.md](verification.md). CI runs setup, native page, render parity, comment/count, search, media, logical recovery, and browser tests. The database uses PostgreSQL 18, the client and server major versions match, and PITR uses a separate isolated cluster. Workflows pass actionlint static checks. Deployment methods and troubleshooting are covered in the next section.

## 9. SV1 automated deployment

Before the first upgrade to a signed package that contains only the native entry point, update the SV1 host agent and deploy receiver according to [Native Web upgrade and rollback](native-web-cutover.md), and verify the native `v1.0.0` that is still running. Maintainers use the atomic push command in the contributing guide. After main CI completes, check the GitHub `Deploy SV1` run. It shows the version, full SHA, main CI, and host job number. Also check SV1's `/srv/sloray/current/COMMIT`, loopback native probe, two-instance readiness, renderer fingerprint, and public HTTPS.

### Onboarding and key rotation

- The `production` environment allows only `main`, and the `cd-rehearsal` environment allows only `dev`. Configure `SV1_HOST`, a separate `SV1_DEPLOY_KEY` secret, and the `SV1_HOST_KEY` variable in each environment. The current SV1 host public key and the login public keys for the deploy and rehearsal accounts each use P-384. Read the enabled host public key through a management SSH connection that you have confirmed is trusted, and enter `ecdsa-sha2-nistp384 <base64 public key>` (without comments) into `SV1_HOST_KEY` for both environments. Do not treat the host public key as a login public key, and do not share login keys between the two environments. Actions strictly verify the host public key, do not establish trust from network scanning, and use a verified OpenSSH client for post-quantum hybrid key exchange.
- As root, use the existing management channel to upload the reviewed deployment scripts, two dedicated public keys, and the official `gh_2.92.0_linux_amd64.tar.gz`. In the corresponding checkout directory, run `deploy/cd/bootstrap-sv1.sh <deploy.pub> <rehearsal.pub> <gh.tar.gz>`. The script verifies the CLI download, pins the forced command, installs sudo rules limited to that receiver, and reads site health once. It uses the current OpenResty and TLS configuration. When version scripts or verification tools change, update the receiver through the management channel.
- For rotation, generate a new dedicated P-384 key for the corresponding environment (`ssh-keygen -t ecdsa -b 384`). First, as root, add the new public key with the same `restrict,command` to the appropriate `/var/lib/sloray-cd-ssh/<account>/.ssh/authorized_keys`, then update the GitHub environment secret. After verifying `status <run-id>-<attempt>` with the new identity, remove the old public key. Keep management SSH, database, R2, and site owner keys in place.

### Status, retries, and switch back

- If a main CI job fails, fix it in a later version or rerun the failed gate. Deployment is triggered automatically after all gates pass. Artifacts are retained for 30 days. If an artifact expires, rerun the full main CI. If the same version is already installed but the new build has a different digest, prefer restoring from the original artifact, or approve a new version.
- If Actions disconnects, the installation continues under systemd on SV1. Check `journalctl -u sloray-cd-production-<run-id>-<attempt>`. A retry after a host interruption restores the persisted activation record and then continues with the same installation package. Repeated requests for a successful version only check health.
- If you need a manual switch back, pause new releases and have an SV1 administrator run `/usr/local/libexec/sloray-cd/server.py rollback v<installed-version>`. The minimum rollback baseline is native `v1.0.0`. Switching back uses the transaction log, read-side compatibility checks, and a rolling restart of both instances. After it succeeds, check the home page and readiness status from the public network. The database keeps its existing schema.
- After the renderer fingerprint changes, the old generation continues to serve the public view. After the candidate is prepared successfully, perform a database coverage check every 10 seconds, waiting up to about 10 minutes. Perform the atomic switch after the public content is covered. On timeout, restore the previous application version. Completed candidate results can be reused when retrying the same package.

The host verify-only rehearsal is triggered manually on `dev` through GitHub's `Rehearse SV1 deployment`. It uses a dedicated identity to verify provenance, digest, version, and health status, and confirms that `InvocationID` and `current/COMMIT` are unchanged. The rehearsal baseline is native `v1.0.0`; after advancing, synchronize the workflow and receiver baseline. Cross-version switching back from the official `v1.0.0` original package is verified separately in an isolated environment.

## 10. Uninstall and complete cleanup

Uninstalling deletes the database, media objects, and release directory, with **no rollback**. First complete a backup according to [Backup and restore](backup.md), confirm that you no longer need the site content, and decide how to handle the domain, object storage, and GitHub deployment credentials.

The following commands assume default paths and systemd units. If you customized `SLORAY_ROOT`, `SLORAY_ETC`, ports, or Nginx file names, replace them with your actual values. Hosts that use SV1 automated deployment also need to clean up the deploy receiver; see step 7.

1. Stop and disable the services. If a unit is missing, ignore the corresponding error:

   ```bash
   sudo systemctl disable --now \
      sloray@8080 sloray@8081 sloray-worker.timer \
     sloray-worker.service sloray-render.service
   ```

2. Remove the systemd units and reload:

   ```bash
   sudo rm -f /etc/systemd/system/sloray@.service \
     /etc/systemd/system/sloray-worker.service \
     /etc/systemd/system/sloray-worker.timer \
     /etc/systemd/system/sloray-render.service
   sudo systemctl daemon-reload
   sudo systemctl reset-failed
   ```

3. Remove the Nginx site and reload. Certificates are issued by the target host's own ACME process. Follow that process to remove the corresponding certificates and renewal jobs. Do not let Nginx continue to proxy removed upstreams.

   ```bash
   sudo rm -f /etc/nginx/sites-enabled/sloray /etc/nginx/sites-available/sloray
   sudo nginx -t && sudo systemctl reload nginx
   ```

4. Remove the application and configuration. `/srv/sloray/shared/config.json` and `/etc/sloray/api.env` contain secrets and connection strings; before deleting them, confirm that no other service references them:

   ```bash
   sudo rm -rf /srv/sloray /etc/sloray
   ```

5. Drop the database and role (irreversible). If the role is still referenced by other database objects, resolve the references first; do not force the drop. Decide whether to uninstall the Chinese search extension and system packages such as `pg_jieba` according to host policy:

   ```bash
   sudo -u postgres dropdb sloray
   sudo -u postgres psql -v ON_ERROR_STOP=1 -c 'DROP ROLE sloray;'
   ```

6. Clean up the site-dedicated public object storage and CDN, and revoke unused S3 keys and CDN tokens. If the private originals bucket still contains archives, handle them according to a separate retention policy. Deleting only the CDN cache does not delete objects.

7. Clean up GitHub and the deploy receiver. In the repository's Settings → Environments, delete the unused `SV1_HOST`, `SV1_DEPLOY_KEY`, and `SV1_HOST_KEY` from `production`. Delete the receiver account, `authorized_keys`, and sudoers rules on SV1. Revoke unused OAuth Apps, PATs, and deploy keys.

8. Delete the system user. First confirm that no processes or files are still owned by this user. The user's home directory is `/srv/sloray`, which was already deleted in step 4:

   ```bash
   sudo pkill -u sloray || true
   sudo userdel sloray
   ```

9. Handle DNS and the firewall. Remove domain records that point to this server. Only if this host is dedicated and no longer provides other services should you close ports 80/443 and uninstall packages such as Nginx and PostgreSQL. Keep the SSH management channel.

10. Keep backups and rotate credentials. Store backups according to the retention policy, and delete them only after confirming that you no longer need them. Rotate every key that was ever stored on this host so that deleted copies cannot still access any resource.

## Markdown artifact switchover

`sloray-render.service` runs `sloray render-worker --bootstrap`, starts with the release, and can be restarted independently. If the setup wizard has not been completed, the resident process waits for database configuration. After the first configuration, it automatically backfills and enables the first renderer version without overwriting other versions that are already running or were prepared by the release process. Run manual preparation and switch commands as the deploy account on the host, using the same database configuration as the Axum instances.

```bash
render_admin() {
  sudo systemd-run --quiet --wait --pipe --collect \
    --property=User=sloray --property=Group=sloray \
    --property=EnvironmentFile=-/etc/sloray/api.env \
    --setenv=SLORAY_CONFIG_FILE=/srv/sloray/shared/config.json \
    /srv/sloray/current/bin/sloray render "$@"
}
render_admin prepare
render_admin status
# Check the candidate artifact, task completion, and running read side before running
render_admin activate
```

`--entry` is still accepted for compatibility with older release scripts but is ignored by the native renderer. The service unit no longer sets a web working directory.

Before enabling, verify that the artifacts for posts, pages, and comments match the original view. When the candidate set lacks the latest artifacts for public content, the activation command refuses to switch. Check the remaining/retry counts in `journalctl -u sloray-render` and `render status`. After the worker recovers, it continues processing submitted tasks. When old and new versions coexist briefly, retain the release directories for the current and previous renderers. Before rolling back to a read side that does not yet support artifacts, let public tasks complete, then run `sloray render disable`. This command checks public version coverage to prevent readers from seeing saved new drafts early.

The render state after saving is provided by the API response header `X-Sloray-Render-State`. For sites with generation delays, first check the Admin worker and database. When you need to test the connection pool, you can temporarily enable `RUST_LOG=warn,sqlx::pool::acquire=trace` and JSON logging for each of the two APIs, and use `acquired_after_secs` to measure the time taken for each successful connection acquisition.
