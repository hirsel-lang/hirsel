#!/usr/bin/env bash
# Run the receiver laws in the same staged admission module as the binary.
set -euo pipefail
root=$(cd "$(dirname "$0")/../../.." && pwd -P)
driver=$(realpath "${1:?pass the test driver}")
project=$(realpath "${2:?pass a staged receiver workspace}")
libraries=$(realpath "${3:?pass its libraries}")
"$driver" test "$project/hirsel-code-admission" --libraries "$libraries" \
    --fixture "wasm_laws=$root/core/programs/wasm_laws" \
    --exact local/hirsel_code_admission@0/publication/retain_launch_preserves_every_limit \
    --exact local/hirsel_code_admission@0/publication/retain_launch_refuses_malformed_operands \
    --exact local/hirsel_code_admission@0/publication/retain_launch_target_plans \
    --exact local/hirsel_code_admission@0/publication/retain_launch_installed_record \
    --exact local/hirsel_code_admission@0/publication/retain_launch_compiles_checked_modules \
    -j 2 --test-timeout 300 --rerun --no-cache-write
