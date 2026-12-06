#!/usr/bin/env bash
# Run from a reviewed checkout through an existing root SSH connection to SV1.
set -euo pipefail
[[ $EUID -eq 0 && $# -eq 3 ]] || { echo "usage: bootstrap-sv1.sh deploy.pub rehearsal.pub gh.tar.gz" >&2; exit 2; }
deploy_key="$(cat "$1")"
rehearsal_key="$(cat "$2")"
gh_archive="$(realpath "$3")"
cd "$(dirname "$0")"
dest=/usr/local/libexec/sloray-cd
[[ -s /srv/sloray/current/COMMIT ]] || { echo "install the site before enabling CD" >&2; exit 1; }
[[ ! -e /srv/sloray/.activation ]] || { echo "finish the preceding installer recovery before replacing the receiver" >&2; exit 1; }
[[ "$(curl --noproxy '*' -fsS --max-time 5 --resolve blog.sloray.com:443:127.0.0.1 https://blog.sloray.com/__sloray_native)" == native ]]
if systemctl is-active --quiet sloray-web || systemctl is-enabled --quiet sloray-web; then
  echo "complete the Axum cutover before replacing the receiver" >&2
  exit 1
fi
# SV1's OpenSSH also uses this local name for the P-384 wire key.
p384_wire_name="ecdsa-sha2-nistp"384
key_format="^(${p384_wire_name}|ecdsa-sha2-nistp384) [A-Za-z0-9+/=]+([[:space:]][A-Za-z0-9._-]+)?$"
[[ "$deploy_key" =~ $key_format && "$rehearsal_key" =~ $key_format ]]
[[ "$(cut -d ' ' -f 2 <<< "$deploy_key")" != "$(cut -d ' ' -f 2 <<< "$rehearsal_key")" ]]
printf '%s  %s\n' b57848131bdf0c229cd35e1f2a51aa718199858b2e728410b37e89a428943ec4 "$gh_archive" | sha256sum -c --strict
stage="$(mktemp -d)"
trap 'rm -rf -- "$stage"' EXIT
tar -xzf "$gh_archive" --strip-components=2 -C "$stage" gh_2.92.0_linux_amd64/bin/gh
"$stage/gh" --version

install -d -m 0755 -o root -g root "$dest" "$dest/installer" /var/lib/sloray-cd-ssh
install -d -m 0700 -o root -g root /var/lib/sloray-cd{,/production,/rehearsal}
install -m 0755 -o root -g root server.py site-check.sh ssh-gate "$stage/gh" "$dest/"
install -m 0755 -o root -g root ../scripts/{activate-release.sh,install-release.sh,rollout.sh} "$dest/installer/"
install -m 0644 -o root -g root ../scripts/{activation-journal.sh,render-compat.sh,validate-release.py,release-layout.sh} "$dest/installer/"

for account in sloray-deploy sloray-rehearse; do
  key="$deploy_key"
  if [[ "$account" == sloray-rehearse ]]; then key="$rehearsal_key"; fi
  directory="/var/lib/sloray-cd-ssh/$account"
  if ! id "$account" >/dev/null 2>&1; then
    useradd --system --user-group --home-dir "$directory" --no-create-home --shell /bin/sh "$account"
  fi
  [[ "$(getent passwd "$account" | cut -d: -f6)" == "$directory" ]]
  [[ "$(id -Gn "$account")" == "$account" ]]
  [[ "$(getent shadow "$account" | cut -d: -f2)" == '!'* ]]
  install -d -m 0755 -o root -g root "$directory" "$directory/.ssh"
  printf 'restrict,command="%s/ssh-gate" %s\n' "$dest" "$key" > "$stage/authorized_keys"
  install -m 0644 -o root -g root "$stage/authorized_keys" "$directory/.ssh/authorized_keys"
done

printf 'sloray-deploy,sloray-rehearse ALL=(root) NOPASSWD: %s/server.py\n' "$dest" > "$stage/sudoers"
visudo -cf "$stage/sudoers"
install -m 0440 -o root -g root "$stage/sudoers" /etc/sudoers.d/sloray-cd
visudo -c
"$dest/site-check.sh" health
