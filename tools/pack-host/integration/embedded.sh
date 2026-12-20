#!/usr/bin/env bash
# Run in a private delegated scope. Arguments are a trusted sibling binary
# and its independently supplied SHA-256. Never attach to a preexisting leaf.
set -euo pipefail
H="${HIRSEL:-$HOME/.hirsel/bin/hirsel}"
root="$(cd "$(dirname "$0")/.." && pwd)"
scratch="$(mktemp -d)"
trap 'rm -rf -- "$scratch"' EXIT
export EMB_FIXTURE="$scratch"
export EMB_PARENT="${DELEGATED_PARENT:-/sys/fs/cgroup$(cut -d: -f3 /proc/self/cgroup)}"
export EMB_DIGEST="${2:?expected sibling SHA-256}"
install -m 700 "${1:?expected sibling helper}" "$scratch/verified-helper"
mkdir "$scratch/proof"
cp -r "$root"/{host,unicode,evaluator,pack-ops,pack-runtime,source,mod,hirsel.hcfg,hirsel.lock} "$scratch/proof/"
cd "$scratch/proof"
# Isolate the opt-in grant and fixture from ordinary host tests.
cp "$root/integration/embedded.hirsel" host/tests/
sed -i '/("tests\/helper.hirsel", "helper")/a\            ("tests/embedded.hirsel", "helper"),' host/hirsel.hcfg
sed -i '/grants: \[$/a\            Env(["EMB_FIXTURE", "EMB_PARENT", "EMB_DIGEST"]),' host/hirsel.hcfg
"$H" test host --frozen --backend cranelift --cc /usr/bin/cc --runtime "$root/.build/ordinary.a" -j2 --test-timeout 300 --rerun \
    --exact local/hirsel_pack_host@0/helper/delegated_helper_cleanup \
    --grant Foreign=local/pack_ops@0/pack/Host --grant Foreign=local/pack_runtime@0/runtime/Host </dev/null
