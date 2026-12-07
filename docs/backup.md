# Backup and recovery

Logical backups and PITR address different recovery objectives. The database, public artifacts, runtime configuration, and operational credentials all need restricted off-host copies. Old private buckets still in use are stored separately as needed. Before recovery, choose a point in time and rehearse in an isolated environment first. Operations switch the entry point only after verification. Repository tests do not touch the production database directory.

## Logical backups

`deploy/scripts/backup-postgres.sh` reads SLORAY_DATABASE_URL from the environment. The pg_dump client used by the script must have a major version no lower than the server's. BACKUP_DIR defaults to /var/backups/sloray, with directory permissions 0700 and file permissions 0600. RETAIN_DAYS defaults to 14 and must be a positive integer.
The password is passed only into the child process environment. PGPASSWORD must not be collected by logs or monitoring.

Operations can use a restricted environment file through a transient systemd service:

```bash
sudo systemd-run --wait --collect \
  -p EnvironmentFile=/etc/sloray/api.env \
  /srv/sloray/current/deploy/scripts/backup-postgres.sh
```

Run the same operation periodically from cron or an existing scheduler. Deployments that use only JSON configuration must read database_url from that private file into the backup process environment. Do not copy the password to the command line, logs, or public configuration. The backup script supports common URI parameters such as sslmode/sslrootcert/sslcert/sslkey. Unknown parameters fail closed.

The artifact is first written to a temporary file. Only when pg_dump succeeds and pg_restore --list can read it is it named as a completed file. The script also generates a SHA-256 manifest. When SLORAY_BACKUP_BUCKET is configured, rclone or aws is required: `SLORAY_BACKUP_UPLOADER=rclone|aws` can select one explicitly. rclone uses the configured remote:path, and aws uses s3://bucket/prefix with the host's own endpoint/credential configuration. Local old files past the retention period are cleaned up only after both the dump and the SHA-256 have been uploaded successfully. A remote failure preserves old backups. Do not report "local dump succeeded" as "remote backup completed". Object storage version retention and off-host lifecycle must be configured separately.

Verifying the directory and hash cannot replace recovery. Run the following in a new database (do not use the production database name):

```bash
cd /var/backups/sloray
sha256sum --check <file>.dump.sha256
createdb --template=template0 --encoding=UTF8 sloray_restore_drill
pg_restore --exit-on-error --no-owner --no-privileges \
  --dbname=sloray_restore_drill <file>.dump
```

Use restricted .pgpass/PGSERVICE configuration or a child process environment for connection credentials. Check users, posts, revisions, comments, media, outbox, sessions, and migration records, then start an isolated Axum instance to verify reads. The sessions and setup token copied during the rehearsal are secrets. Before restoring external service, rotate deployment credentials and revoke old sessions. Keep object operation worker stopped first to avoid the rehearsal replaying production deletion or CDN cleanup tasks.

`scripts/smoke-backup.py` creates two temporary databases, performs a real dump and restore, and checks all 32 tables one by one, including tag history links, page revisions, friend link applications, site owner relationship, and theme footer links.
`test-backup.sh` verifies that an upload failure does not clean up old backups, that the password does not enter dump parameters, and that cleanup succeeds and invalid configuration is rejected.

## Public media artifacts

Use a separate object backup job to copy the `media/` prefix of the public bucket, preserving the original object keys and `Content-Type: image/webp`. The backup target uses restricted read/write permissions and an independent retention period. In the same recovery rehearsal, verify the selected database snapshot and object manifest. The object backup retains the byte checksum result of each copy. For old `v1` artifacts, the checksum from the object backup is authoritative. The byte count and SHA-256 for the `v2` rendition are recorded in `media.renditions`. After export, you can run `sha256sum --check` against the restored files.

```sql
SELECT part->>'sha256' || '  media/' || media.id || '/v2/' || (part->>'name') || '.webp'
FROM media CROSS JOIN LATERAL jsonb_array_elements(media.renditions) part
WHERE media.deleted_at IS NULL AND media.verified;
```

First put the objects that pass verification back under their original keys, then connect an independent site to the restored database and spot-check covers, article body images, and lightboxes. Directories, domain names, and old `v1` object keys are retained with the original site records. Restore the production worker only after confirming that recovery succeeded.

## PITR

pg_dump does not include the physical state required for WAL recovery. PITR requires a physical base backup before the target and a complete WAL chain from the base backup to the target. You cannot recover when archived segments are missing.
The [PostgreSQL continuous archiving and PITR manual](https://www.postgresql.org/docs/18/continuous-archiving.html)
is the basis for host configuration. Choose the same major version for the documentation and the server.

Operations must implement the following:

1. Set wal_level to replica or higher, enable archive_mode, and choose a persistent off-host archive directory or service. The archiver returns zero only on success and refuses to overwrite existing archives with different content. Do not copy only to the same failing disk.
2. After verifying that the archive is recoverable, take a base backup with pg_basebackup and verify it with pg_verifybackup. Also save the PostgreSQL configuration, roles and permissions, and recovery credentials to avoid mixing WAL from different clusters.
3. Continuously monitor archive failures, backlog, and disk capacity. Clean up WAL according to the base backup chain; do not directly apply the day-based cleanup used for logical backups.
4. Restore the base backup on an isolated instance and configure restore_command, recovery_target_time, and recovery_target_action. Create recovery.signal, use a different port, and disable the production worker.
5. Check that records before the target exist and records after the target do not exist. Confirm that the database has completed recovery before deciding to switch.

Host operations manages production continuous archiving and retention policies. The repository does not automatically rewrite existing PostgreSQL configuration.
`scripts/smoke-pitr.py` uses two temporary clusters, a physical base backup, local WAL archiving, and point-in-time recovery to verify retention of base/keep, exclusion of discard, and promotion after recovery. It proves that the recovery procedure is executable, but it cannot prove that production off-host archiving, object storage backups, or a quarterly schedule have been configured.

The rehearsal waits for the complete archiving of the specified WAL segment and the archive success marker, then waits for `pg_is_in_recovery()` to be false. The wait limit is set to 60 seconds, and database queries have a separate 5-second timeout. Accepting read-only connections does not mean that recovery and promotion have completed. On failure, output the tail of the primary and recovery database logs, and save the complete logs, target time, required WAL, and final recovery state. CI uploads them as `pitr-diagnostics`. Locally, you can specify the log directory with `SLORAY_PITR_LOG_DIR`. If not specified, failure logs are saved in a separate temporary directory displayed in the terminal. Temporary database contents are still cleaned up.

## Rehearsal records

At least once per quarter, record the backup time, target time, hash, database and tool versions, recovery duration, table-by-table verification, and page read/write results. Determine RPO/RTO from host measurements and backup frequency; do not infer them from a small local dataset. See [verification.md](verification.md) for the output of this isolated run.
