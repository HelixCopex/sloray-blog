# ADR-0012: Web setup wizard + single binary + built-in systemd unit

**Status:** Accepted

## Context

The original deployment flow required three steps: SSH into the server, edit `/etc/sloray/api.env` to fill in the database connection string, then restart the service. That flow has a serious flaw: **if the configuration is wrong, the service will not start**.

- One wrong character in the password and the process exits immediately. Your only option is to SSH back in and edit the file.
- This is exactly the root cause of "the deployment flow is not friendly enough". All configuration happens **before** the service starts, and the service has no chance to tell you what is wrong.

At the same time, `cargo install` can only install the executable; it cannot put a systemd unit into `/etc/systemd/system`. So "install with cargo and it starts on boot" is not achievable.

## Decision

Do three things together:

1. **Add a web setup wizard** (`/setup`), authenticated with a one-time setup token. The service **starts as usual in an unconfigured state**. You open the wizard with the token and fill in the database, S3, and site address. The wizard writes the configuration to `/srv/sloray/shared/config.json`, and the configuration takes effect immediately.
2. **Merge into a single binary**, `sloray`, with subcommands: `serve` / `migrate` / `systemd` / `setup-token`.
3. **Compile the systemd unit template into the binary**, then render it to disk and enable it with `sloray systemd install`.

## Rationale

1. **"Won't start" is the worst failure mode.** Letting the service keep listening when configuration is missing or wrong, and showing the error on the page, is far better than making people search through `journalctl`. The cost is one more "degraded" state in the process. It is worth it.
2. **The wizard must be self-contained.** It has to work at the moment when there is no database yet and possibly no Caddy, domain, or TLS. So **Rust renders the HTML itself**, with no dependency on Astro. Having zero dependencies is a **necessary condition** for this feature, not a style choice.
3. **A one-time token instead of a fixed password.** Once an unconfigured instance is scanned on the public internet, `admin/admin`-level default credentials amount to handing the instance to someone else. The token is a 244-bit random value, written to a 0600 file and printed to journald. It costs about the same to use as a fixed password, but it cannot be guessed.
4. **Single binary.** The systemd unit, migrations, and setup token all depend heavily on where the binary is. Splitting into multiple binaries only makes paths and versions more likely to mismatch. You also only need to run `cargo install` once.
5. **Template compiled into the binary.** Use `current_exe()` to get the real path instead of guessing `~/.cargo/bin` or `/usr/local/bin`. At the same time, the shell side (`activate-release.sh`) renders the same template, keeping a single source of truth.

## Costs and constraints (must hold)

* **This is the only hardening relaxation introduced by the web configuration interface**: the systemd unit goes from whole-filesystem read-only to `ProtectSystem=strict` + `ReadWritePaths=/srv/sloray/shared`. **Do not widen it further**. A unit test asserts that the writable path appears exactly once.
* **The configuration file must be JSON**: it has to hold the database password and the S3 secret, and `serde_json`'s escaping has extensive validation. Hand-written TOML strings are prone to fail on quotes and backslashes.
* **The `Recoverable` state is deliberately kept**: when a database is configured but unreachable, `/setup` still accepts the token. Otherwise one mistyped password would again leave the instance recoverable only over SSH, reintroducing the problem solved earlier.
* The page **never echoes** the connection string password (`mask_database_url` is covered by tests).
* Every dynamic value that goes into HTML must pass through `html::escape` (tests cover attribute injection).

## Relationship to earlier decisions

* **Amends ADR-0006**: migrations still do not run when `serve` starts. But the setup wizard **may** run them once while applying the first configuration, taking the same advisory lock (`migrate_up_with_lock`). This is one-time initialization, not a regular startup path.
* ADR-0007 (database sessions) is unchanged: after the wizard completes, login state still goes through the `sessions` table.
* ADR-0011 (compiling on the VPS) is unchanged, and complements installing the unit via `cargo install`: the former is a versioned-directory deployment, the latter a lighter installation method.

## Re-evaluation triggers

* If future support covers multi-tenancy or configuration shared across multiple instances, file-level configuration will become a bottleneck.
* If configuration options that require a restart to take effect are introduced, the wizard will need to guide the user through restarting the service.
