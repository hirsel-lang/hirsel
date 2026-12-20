# Direct simulation gates

## Fleet handoff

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

## Scale and Store gates

Pipe a single fresh Fleet scale test report into
`hirsel run tools/tests/direct --frozen -- fleet 50` or use `fleet 1000` for
nightly. The selected host count must match the executed law.

For Store, use `hirsel run tools/tests/direct --frozen -- seed SHA RUN_NUMBER`
to derive a seed, or supply an explicit unsigned seed. Pipe two newline-separated
reports from the exact crash law into
`hirsel run tools/tests/direct --frozen -- store SEED`. Both runs must report
one fresh body and the same trace and reached fault. The Linux workflow records
the reproduction command before the first run, including on compiler failure.
