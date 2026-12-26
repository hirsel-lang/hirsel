# Simulation campaigns

The nightly workflow in `.github/workflows/sim.yml` runs the pure-Hirsel simulation package with
faulted network and filesystem adapters, starvation detection, and the persistent `prop-corpus-v2`
property corpus.

The focused native command is:

```sh
HIRSEL=/home/sam/.cache/hirsel/self-host/hirsel
HIRSEL_CACHE_DIR=/home/sam/.cache/hirsel
"$HIRSEL" test core/programs/store --libraries core --package-store core/vendor --frozen --all \
  --sim --sim-strategy pct3 --sim-skew bounded --sim-fail-on-starvation \
  --property-corpus prop-corpus-v2 --seeds 32 --grant Tasks --grant Env
```

The campaign plan is defined in [`tools/ci/sim`](ci/sim). It records non-zero latency, jitter,
partitions, and disk-fault budgets so a simulation run cannot silently fall back to a sterile
adapter.
