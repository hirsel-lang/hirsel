#!/usr/bin/env bash
set -euo pipefail
out=$(realpath "${1:?build directory}")
seed=$(realpath "${2:?bootstrap compiler}")
cp "$out/sim.shell" input.shell
"$seed" self-host stage --tasks-shell input.shell --out sim-kit
cmp input.shell sim-kit/toolchain/tasks-shell
digest=$(sha256sum input.shell | cut -d' ' -f1)
grep -Fq "\"tasks_shell_digest\":\"$digest\"" sim-kit/record.json
kit() { (cd sim-kit && find . -type f -exec sha256sum {} + | sort); }
before=$(kit)
head -c 4096 input.shell > refused.shell
if "$seed" self-host stage --tasks-shell refused.shell --out sim-kit 2> refused.err; then exit 1; fi
grep -Fq 'invalid --tasks-shell' refused.err
test "$(kit)" = "$before"
"$seed" self-host stage --out sim-kit
test ! -e sim-kit/toolchain/tasks-shell
grep -Fq '"tasks_shell_digest":null' sim-kit/record.json
