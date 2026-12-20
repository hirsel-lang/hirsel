#!/usr/bin/env bash
set -euo pipefail
out=$(realpath "${1:?build directory}")
seed=$(realpath "${2:?bootstrap compiler}")
cp "$out/sim.shell" input.shell
"$seed" self-host stage --tasks-shell input.shell --out sim-kit
cmp input.shell sim-kit/toolchain/tasks-shell
digest=$(sha256sum input.shell | cut -d' ' -f1)
grep -Fq "\"tasks_shell_digest\":\"$digest\"" sim-kit/record.json
