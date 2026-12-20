# Seeded Fleet handoff

From the repository root, run the fixed handoff and check that exactly one
Direct body executed and passed with seed 9272. Use Bash with pipefail so a
failed test command also fails the gate.

```bash
set -o pipefail
hirsel test core/programs/fleet --all \
  --exact hirsel.ai/fleet@1/laws/move_during_pending_deploy_survives_ambiguous_claim \
  --seed 9272 --frozen --package-store core/vendor --grant Fs --grant Clock \
  --grant Telemetry --grant Tasks --grant Stdout --backend direct --rerun \
  --no-cache-write --test-timeout 300 --json |
  hirsel run tools/tests/direct --frozen --
```

The current compiler refuses seeded simulation with live grants. Keep the
seed and all grants when checking for support. To test the report checker
independently, run `hirsel test tools/tests/direct --all --filter fleet_handoff_ --frozen --rerun`.
