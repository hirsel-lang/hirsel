#!/usr/bin/env bash
set -euo pipefail
bash "$src/compiler/hirsel-code-admission/installed/test.sh" "$out/x86_64/child/validate" "$cli" --no-cache |
    tee "$out/receiver.log"
grep -Fx 'test result: 5 passed, 0 failed, 0 timed out, 0 cached, 0 not run' "$out/receiver.log"
for law in installed_entry installation_is_not_caller_data bound_index engine_real engine_cancel; do
    test "$(grep -c "^pass executed local/hirsel_code_admission@0/publication/publication_$law " "$out/receiver.log")" = 1
done
