#!/usr/bin/env bash
# Build only the client. The runner's stock SSH may lack SV1's hybrid KEX names.
set -euo pipefail
version=10.6p2
archive="openssh-$version.tar.gz"
dir="$(mktemp -d "${RUNNER_TEMP:?}/sloray-ssh.XXXXXXXX")"
curl --fail --silent --show-error --location --retry 3 --max-time 120 \
  "https://cdn.openbsd.org/pub/OpenBSD/OpenSSH/portable/$archive" -o "$dir/$archive"
# SHA-256 from https://www.openssh.org/txt/release-10.6p2
printf '%s  %s\n' 9ae44872090cf2f06b3cf9ff147e7f16f309671340763ed2f99248398ae29d5b "$dir/$archive" |
  sha256sum --check --strict
tar -xzf "$dir/$archive" -C "$dir"
cd "$dir/openssh-$version"
./configure --without-pam
make -j2 ssh
./ssh -V
./ssh -Q kex | grep -Fx mlkem768x25519-sha256
install -D -m 0755 ssh "$dir/bin/ssh"
printf '%s\n' "$dir/bin" >> "${GITHUB_PATH:?}"
