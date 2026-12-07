# Native web upgrade and rollback

This document corresponds to [ADR-0074](adr/0074-axum-only-and-single-media-bucket.md). The new release does not require the Astro HTTP service, port 4321, or a mode flag. The minimum rollback version is the officially signed `v1.0.0` running natively. Sites still using Astro HTTP must complete the native switch on `v1.0.0` before upgrading. For the old cutover steps, refer to the manual preserved at that tag. [v1.0.0 cutover manual](https://github.com/HelixCopex/sloray-blog/blob/v1.0.0/docs/native-web-cutover.md)

## Verify the rollback package first

Use the officially signed `v1.0.0` archive and provenance attestation retained in controlled storage. The verification script checks the archive SHA-256, GitHub repository, build and signing commits, and `main` CI identity. Do not substitute files rebuilt from the same tag for the official package. For the initial download entry points, see [original package](https://github.com/HelixCopex/sloray-blog/actions/runs/47538041078/artifacts/15940955675) and [provenance attestation](https://github.com/HelixCopex/sloray-blog/actions/runs/47538041078/artifacts/15940188250). The Actions archive expires on 2027-01-04 UTC. For long-term retention, save both the archive and the attestation; do not commit them to Git.

```bash
bash scripts/verify-native-rollback-baseline.sh "$archive" "$proof"
SLORAY_ROLLBACK_ARCHIVE="$archive" \
  SLORAY_TEST_DATABASE_URL="$(./scripts/dev-db.sh url)" \
  python3 scripts/smoke-native-cutover.py
```

First, build the candidate Rust binary and frontend artifacts. The rehearsal uses an isolated database, two Axum instances, a real TLS proxy, and a browser. Test the forward upgrade, switching back to native `v1.0.0`, and the availability of hashed assets from both generations. If you do not specify the official package, the local rehearsal uses temporary keys and fixtures to cover the same mechanism; it cannot replace validation against the real old version. You can also manually run GitHub `CI` with `verify_v1_rollback` enabled; this option uses only pinned GitHub artifacts that have not expired. The release script's start/stop order and interruption recovery are checked separately by `deploy/scripts/test-activate-release.sh`.

## SV1 change sequence

1. First confirm that both Axum instances of `v1.0.0` are ready, the current Markdown fingerprint and coverage checks pass, and confirm the rollback package, the local directories for the previous and new versions, and a recoverable configuration backup. Validate the candidate deploy receiver, proxy, and signed package in an isolated environment with the same topology. Also complete the read-only precheck and object backup check as described in [media upgrade](media.md#upgrade-from-dual-buckets).
2. Keep the running native `v1.0.0` unchanged and adopt the application traffic routing from the new `deploy/nginx/sloray.conf`. OpenResty on SV1 is managed by the panel. Update only the site's application and upstream snippets, retaining the existing TLS, ACME, HTTP/3, logging, and error pages. Run `nginx -t` first, then reload. Use loopback HTTPS to confirm that the admin probe `/__sloray_native` returns `native`; the probe must not be available on the public network. Verify the home page, readiness, login redirect, hashed assets from both generations, and a 404 for a missing file.
3. On SV1, upload `deploy/cd` and `deploy/scripts` from the reviewed checkout through the existing root management channel. Run `python3 -I deploy/cd/prepare-sv1.py --check` to check the current baseline, deploy lock, and panel snippets, then use `--apply` to back up the configuration and update the proxy and existing deploy receiver. The script replaces only the panel application traffic routing and deploy receiver code; it does not change the SSH login key, sudo rules, or GitHub CLI. If it fails, restore the original files and reload the proxy as needed. The script outputs a root-only backup directory. First confirm that GitHub `cd-rehearsal` uses the same verified P-384 host public key as production, then run verify-only through the dedicated rehearsal identity to confirm that neither `current/COMMIT` nor the service InvocationID changes. Transitional markers and the disabled old web unit can remain until the official upgrade. Actually activating the pure native package must wait for a maintainer release, a successful full `main` CI run for the same commit, and delivery by the official CD.

## Troubleshooting

If acceptance fails or a host task is interrupted, read the activation log through the deploy receiver's recovery flow. For a normal switch back, use the host administrator's `server.py rollback v1.0.0` or a newer verified version. Do not manually modify `current`. During recovery, retain hashed assets from both generations and a backward-compatible database schema; first confirm Markdown read-side coverage, then verify both Axum instances, production HTTPS, and Admin read/write. Old Astro versions are no longer within the scope of automatic switch back.
