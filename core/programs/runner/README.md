# Runner

Runner serves a Place. It dispatches registered calls, runs transactions against Store and delivers the resulting query diffs to subscribers. It also runs Rooms and triggers.

Start with [Places in ten minutes](../../../docs/PLACES.md). See the [specification](RUNNER-SPEC.md) for serving and replay behavior.

## Replay a grant failure

From the checkout root, run the [mint laws](grant_mint_model_laws.hirsel)
against the [grant reducer](grant_mint_model.hirsel). Only the two display
examples request stdout. Read their output in `result.tests[].stdout`.

```bash
hirsel test core/programs/runner --package-store core/vendor --frozen --all \
  --exact runner@1/grant_mint_model/grant_shortest_failure \
  --exact runner@1/grant_mint_model/grant_stall_cycle \
  --grant Stdout --rerun --test-timeout 300 -j 2 --json
```

A single faulty call arrives, starts minting and raises. In the shared model
the shortest violation of `mint_fault_fails_only_its_own_request` takes three
steps. Replaying the failure token reproduces the rule and depth. Only one
action is enabled at each step, so the example can show just the last edge.

```text
serving=true / resolve 0 / serving=false
```

The projection exposes one flag and a model action, with no grants, request
contents or private state dump. Depth 2 leaves the failure beyond an open
frontier. Switch to per-use tasks and the graph closes with the fault settled.
Ask for service *after* the fault and the goal is unwitnessed because this
case has no second request.

The liveness example explicitly permits an idle `Open` step while queued
and imposes no fairness requirement. The cycle starts after the first
arrival. Following its prefix and one idle step returns to the same queued
state. This is a property of that scheduling choice.

### What the simulation sees

```bash
hirsel test core/programs/runner --package-store core/vendor --frozen --all \
  --exact runner@1/runner/simulated_call_queue --sim --seed 0 --grant Tasks \
  --rerun --test-timeout 300 -j 2
```

The [simulation](runner-permission-laws.hirsel) runs the production
[mint worker](runner-mint.hirsel) under the seeded scheduler. The first call
receives a capacity refusal and the next succeeds. `conforms` accepts the
recorded replies. The model boundary hides arrivals, so the same answers
fit both serial arrivals and two calls queued before the first mint.
[`judge`](../../std/api/model.md) retains both paths as `Ambiguous` for
“at most one call queued”. The replies alone cannot establish queue occupancy.
