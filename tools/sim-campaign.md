# Simulation campaigns

The nightly workflow in `.github/workflows/sim.yml` runs the pure-Hirsel simulation campaign across
8 sharded runners using `core/tools/vopr` (slicing, failure recording, verdict joining, and failure
history) and `tools/ci/sim` (verified pure-simulation law inventory, package batching, v2 JSON
report conversion, and shard state receipts).

The focused native simulation command is:

```sh
HIRSEL=/home/sam/.cache/hirsel/self-host/hirsel
HIRSEL_CACHE_DIR=/home/sam/.cache/hirsel
"$HIRSEL" test core/programs/store --libraries core --package-store core/vendor --frozen --all \
  --sim --sim-strategy pct3 --sim-skew bounded --sim-fail-on-starvation \
  --seeds 16 --grant Clock --grant Tasks --grant Env \
  --exact store@1/store/test_store_crash_sim
```

Note: `--property-corpus DIR` (with an owner-only `chmod 700` directory inside the checkout) is for
ordinary or single-seed property runs and cannot be combined with `--seeds N`.

The pure-simulation inventory and evidence bridge live in [`tools/ci/sim`](ci/sim), and the shard
slicer and receipt verifier live in [`core/tools/vopr`](../core/tools/vopr).
