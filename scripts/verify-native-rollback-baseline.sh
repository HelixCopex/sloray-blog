#!/usr/bin/env bash
# Verify the original production artifact, not a rebuild of the rollback tag.
set -euo pipefail
if [[ $# != 2 ]]; then
    printf 'usage: %s <v1.0.0 archive> <GitHub attestation bundle>\n' "$0" >&2
    exit 2
fi

archive=$1
proof=$2
digest=f346999e5b4386b4ad8a7e6ba4d6006bbc7169ca66e5e0a812494bad368d98f3
commit=975eb44296eb236b91741cc74f5cfc9d2f41cf10
repository=HelixCopex/sloray-blog

actual=$(sha256sum < "$archive")
if [[ ${actual%% *} != "$digest" ]]; then
    printf 'v1.0.0 正式发布包 SHA-256 不匹配\n' >&2
    exit 1
fi

gh attestation verify "$archive" --repo "$repository" --bundle "$proof" \
    --cert-identity "https://github.com/$repository/.github/workflows/ci.yml@refs/heads/main" \
    --source-ref refs/heads/main --source-digest "$commit" --signer-digest "$commit" \
    --deny-self-hosted-runners --predicate-type https://slsa.dev/provenance/v1
printf 'PASS 已验证 v1.0.0 正式回滚包的 SHA-256 和构建来源\n'
