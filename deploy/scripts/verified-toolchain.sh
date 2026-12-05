#!/usr/bin/env bash
# Source in the Debian bootstrap or release builder. The caller owns the scratch directory.

verified_tool_download() {
  local url="$1" algorithm="$2" digest="$3" dest="$4"
  curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL \
    --retry 3 --connect-timeout 10 --max-time 180 "$url" -o "$dest" || return
  printf '%s  %s\n' "$digest" "$dest" | "$algorithm" --check --strict
}

download_rustup_init() {
  local target digest
  case "$1" in
    amd64) target=x86_64-unknown-linux-gnu; digest=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55 ;;
    arm64) target=aarch64-unknown-linux-gnu; digest=9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282 ;;
    armhf) target=armv7-unknown-linux-gnueabihf; digest=3d5771c716551ee55368be40e02859705f06d725b31df07c15e3593be2d2a5de ;;
    *) printf '当前架构没有已校验的 Rustup 安装器，请先安装 Rust：%s\n' "$1" >&2; return 1 ;;
  esac
  # Official rustup release SHA-256 files under the same versioned archive paths.
  verified_tool_download "https://static.rust-lang.org/rustup/archive/1.29.3/$target/rustup-init" sha256sum "$digest" "$2"
}

download_nodesource_key() {
  local dest="$1" keys fingerprints
  local expected=6F71F525282841EEDAF851B42F59B5F99B1BE0B4
  curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL \
    --retry 3 --connect-timeout 10 --max-time 60 \
    https://deb.nodesource.com/gpgkey/nodesource-repo.gpg.key -o "$dest" || return
  keys=$(gpg --batch --show-keys --with-colons "$dest") || return
  fingerprints=$(awk -F: '$1 == "pub" { primary = 1 } $1 == "fpr" && primary { print $10; primary = 0 }' <<<"$keys")
  if [[ "$fingerprints" != "$expected" ]]; then
    printf 'NodeSource 签名密钥与受信指纹不符，请先核验官方轮换公告。\n' >&2
    return 1
  fi
}

unpack_verified_pnpm() {
  local scratch="$2" dest="$3" platform digest
  # Native packages avoid the wrapper's runtime download. Hashes are npm dist.integrity in hex.
  case "$1" in
    amd64) platform=linux-x64; digest=f8ce4def884ce1f73cec001c931c7f5085be7549d67f67a4a3e1dc849b3f3595317a12e17a4372308fc635a35796f77e91647ef7b5d7043e755d192436252dac ;;
    arm64) platform=linux-arm64; digest=731fae17ac6ac04b66ec1f0d57ed6f7b4c4183d81cbb3419e51fb45a0396bca1bf87defc5258d2e81816b358a9206b8681475e5619b73ca98196d5c871cccb5c ;;
    *) printf '当前架构没有已校验的 pnpm 安装包，请先安装 pnpm 12.9.1：%s\n' "$1" >&2; return 1 ;;
  esac
  verified_tool_download "https://registry.npmjs.org/@pnpm/exe.$platform/-/exe.$platform-12.9.1.tgz" sha512sum "$digest" "$scratch/pnpm.tgz" || return
  mkdir -p -- "$dest" || return
  tar --no-same-owner --no-same-permissions --strip-components=1 -xzf "$scratch/pnpm.tgz" -C "$dest"
}
