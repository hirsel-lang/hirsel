#!/usr/bin/env bash
set -euo pipefail
t=$(cd "$(dirname "$0")" && pwd -P)
target=${1:?target}
builder=$(realpath "${2:?hirsel-runtime-build}")
cd "$t/../.."
"$builder" --runtime-build --target="$target" --emit=obj \
    runtime/hirsel-rt-tls/pq tools/self-hosting/prepared_hybrid.hirsel
