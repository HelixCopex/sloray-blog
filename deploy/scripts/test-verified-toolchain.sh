#!/usr/bin/env bash
set -euo pipefail

# shellcheck source=deploy/scripts/verified-toolchain.sh
source "$(dirname -- "${BASH_SOURCE[0]}")/verified-toolchain.sh"
work=$(mktemp -d)
trap 'rm -rf -- "${work:?}"' EXIT

curl() {
  local output='' url=''
  while (($#)); do
    case "$1" in
      -o) output="$2"; shift ;;
      https://*) url="$1" ;;
    esac
    shift
  done
  [[ -n "$url" && -n "$output" ]] || return 1
  printf '%s\n' "$url" >>"$work/requests"
  cp -- "$work/fixture" "$output"
}

gpg() {
  printf 'pub:::::::::\nfpr:::::::::%s:\n' "$key_fingerprint"
  if [[ "$extra_key" == yes ]]; then
    printf 'pub:::::::::\nfpr:::::::::0000000000000000000000000000000000000000:\n'
  fi
}

printf 'test-only download\n' >"$work/fixture"
read -r good_digest _ < <(sha256sum "$work/fixture")
verified_tool_download https://example.invalid/fixture sha256sum "$good_digest" "$work/copy"
cmp "$work/fixture" "$work/copy"

if unpack_verified_pnpm amd64 "$work" "$work/unpacked" 2>/dev/null; then
  echo 'Unverified archive was accepted' >&2
  exit 1
fi
[[ ! -e "$work/unpacked" ]]

key_fingerprint=6F71F525282841EEDAF851B42F59B5F99B1BE0B4
extra_key=no
download_nodesource_key "$work/key"
extra_key=yes
if download_nodesource_key "$work/key" 2>/dev/null; then
  echo 'Keyring with an unexpected additional key was accepted' >&2
  exit 1
fi
extra_key=no
key_fingerprint=0000000000000000000000000000000000000000
if download_nodesource_key "$work/key" 2>/dev/null; then
  echo 'Unverified signing key was accepted' >&2
  exit 1
fi

if download_rustup_init unsupported "$work/rustup-init" 2>/dev/null; then
  echo 'Unsupported architecture was accepted' >&2
  exit 1
fi
[[ ! -e "$work/rustup-init" ]]
if download_rustup_init arm64 "$work/rustup-init" 2>/dev/null; then
  echo 'Unverified Rustup installer was accepted' >&2
  exit 1
fi
[[ ! -x "$work/rustup-init" ]]
[[ "$(<"$work/requests")" == *'/aarch64-unknown-linux-gnu/rustup-init' ]]
echo 'PASS 工具链下载校验、拒绝额外签名密钥与不支持的架构'
