#!/usr/bin/env bash
set -euo pipefail
tool=$(realpath "${1:?pass rt-build}")
target=${2:?pass a desktop target}
cd "$(dirname "$0")/.."
# shellcheck source=runtime/inputs.sh
source inputs.sh
runtime_inputs "$target" ordinary
exec "$tool" --runtime-build --target="$target" --emit=archive "${inputs[@]}" hirsel-store-retain/native "hirsel-store-retain/${target%-*}.hirsel"
