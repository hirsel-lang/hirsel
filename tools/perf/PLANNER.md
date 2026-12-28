# Incremental performance measurements

Use the same state root for nightly, fast and coarse. The three commands read
JSON files below the operator's data grant. Each command prints Markdown by
default. Pass `--json` for the same rows as a JSON object.

1. Run `hirsel-perf planner plan jobs.json --json` with a unique tick ID.
   Dispatch only rows with `run=true`. Rows follow the input order.
2. Run `hirsel-perf planner checkpoint result.json --json` immediately after
   each measurement or failed attempt. Copy the original job, tick, row's
   ticket and plan's `as_of` into the submission. A ticket binds the job,
   resolved files and state generation. On a conflict or uncertain write,
   plan again. Earlier checkpoints survive a crash.
3. Run `hirsel-perf planner view jobs.json` for the board. Use the same tick
   to show its completed measurements. A new plan always treats previous
   completions as reuse, including on restart. A regression retains its
   verdict and counts as either measured or reused.

## Plan and view input

```json
{
  "tick": "fast-1798223400",
  "jobs": [{
    "id": {
      "tier": "fast", "family": "awfy", "workload": "bounce",
      "metric": "cycles", "role": "comparison"
    },
    "kind": "runtime",
    "revision": "517dcc1264c677d20bf0d0c6a16f24783779c61a",
    "horizon_s": 7200,
    "inputs": {
      "runner": "file:awfy/runner", "fixtures": "file:awfy/input-manifest",
      "artifact": "file:awfy/bench", "oracle": "file:awfy/expected",
      "flags": "file:awfy/build-and-run-argv", "grants": "file:awfy/grants",
      "peer": "file:awfy/peer-manifest", "machine": "file:host/hardware",
      "host": "i9", "cpus": "2-3", "load_limit_milli": 250,
      "qualification": "file:host/timing-contract",
      "compiler": null, "stdlib": null, "toolchain": null
    }
  }]
}
```

Each digest field accepts a lowercase SHA-256 or `file:RELATIVE_PATH`.
The CLI hashes local bytes at plan and checkpoint. For remote inputs, supply
verified digests over actual content. Hash sorted path and content digests for
trees. Include the harness, oracle, compiler flags, grants, warmups, clock
policy and peer identity that the runner actually used. Exclude unrelated
source revisions from these inputs. Use `kind=compiler` for compiler jobs
and supply all three compiler, stdlib and toolchain digests. A missing input,
unreadable file or unknown digest requires revalidation. Resolve it and
replan before admitting a measurement.

The stable ID includes tier (`nightly`, `fast` or `coarse`), family, workload,
metric and role. Use separate `base`, `head` and `comparison` jobs for a pair.
For unpaired jobs, the peer digest identifies the explicit unpaired protocol.
For a comparison, hash the exact peer or baseline artifact and method.
Include distinct peer names in workload IDs for simultaneous comparisons.
If a base is unavailable, checkpoint its failure, run the head independently,
and report the comparison as blocked with the exact cause. Preserve the
previous comparison. Never substitute the head for the peer.

## Checkpoint input

Submit an object with `job`, `tick`, `ticket`, `planned_at` (the plan's
`as_of`) and `result`. All times are Unix seconds. A successful result has
this shape.

```json
{
  "outcome": "ok", "tested_at": 1798223405,
  "value": "110", "peer_value": "101", "evidence": "file:awfy/receipt.json",
  "load_milli": 45, "qualified": true, "valid": true, "cause": ""
}
```

Values are decimal strings. Comparisons require a valid peer value. Report
observed load in thousandths, rounded up. The example limit requires load
below 0.25. Set `valid` and `qualified` only after verifying the output and
timing contract for every side. The runner reports `regressed` when its
comparison fails the applicable bound. It remains visible without replacing
the last good value.

For `busy`, `blocked`, `failed`, `quarantined` or `deterministic`, supply a
cause, false qualification and validity, the attempt time and null for
unavailable values, load or evidence. Transient retries back off from one
minute to one hour. A known deterministic failure stays blocked for its
exact closure across restarts and intervening input changes.

Checkpoints live under `measurements/` in the state root. Keep original
receipts, nightly ledger segments and discovery inputs. Append only new
accepted measurements to `history.tsv` and retain their original revision
and timestamp in `live/`. Continue running `bin/hirsel-discover` over those
sources to generate `OPPORTUNITIES.md` and `opportunities.json`.

## Shared kit rollout

Run `hirsel-perf planner rollout jobs.json --json` in place of `planner plan`
when live receipts are available. Supply the usual `tick` and `jobs`, plus
the compiler digest from the shared kit's version output as `kit_digest`,
the full landed Hirsel revision as `landed_sha`, and one entry in
`changes` per job, in the same order. Set each job's `revision` to the
rolled kit revision. A LangArena change entry looks like this.

```json
{
  "measured_sha": "d398c3a3447e09c9092b1f6e14eddaea94aa255a",
  "measured_digest": "a6e3370996434d5de3cb02f253a5f421dfddd1e2e9c5922650e529eeb5bfbf12",
  "repo_sha": "",
  "repo_head": "5b45dbb37864e464b3ad666c712eb439cab469f0",
  "scope": "langarena",
  "components": ["codegen", "runtime", "stdlib"],
  "rolled_paths": ["compiler/hirsel-compiler/native_crc.hirsel"],
  "landed_paths": [],
  "repo_paths": ["speedtest/bench.hirsel"],
  "live_at": 1798248739
}
```

- Diff each measured SHA to the rolled kit for `rolled_paths`, then the kit
  to landed main for `landed_paths`. Include deleted paths and both sides of
  renames. Supply Git paths or component names. Compiler measurements can
  consume `compiler`, including code generation. Peer-only work uses
  `components: []`. Supply the measured compiler digest in `measured_digest`.
  Use an empty string if unknown. Some receipts use `driver_digest` for the
  benchmark executable and record the compiler separately.
- Diff the measured suite repository to its checked-out head for
  `repo_paths`. The planner matches the directory named by `scope` or the
  whole repository for an empty scope. Use empty strings and an empty list
  for absent repository inputs. For older receipts without a repository SHA,
  coarse uses paths committed since measurement and keeps the SHA unknown.
- Retain the previous job's artifact digest in the live receipt. A relevant
  rollout replaces it with a digest of the selected inputs. Keep runner,
  flags, oracle and peer digests specific to the job. Set `live_at` to the
  original Unix measurement second only for a verified, qualified receipt
  with matching inputs. Otherwise use zero. This permits reuse before the
  first checkpoint, within the normal horizon. Existing checkpoints retain
  their expiry, retry and deterministic failure rules.
- Read `plan.rows` for dispatch and checkpoint the corresponding returned
  `jobs` with that plan's ticket and timestamp. Save the tested `repo_sha`
  and `compiler_digest` on new live receipts when applicable.
  Name `target`, or `arch` and `os`, on the inputs and receipts of any
  machine other than x86-64 Linux. A host name alone means x86-64 Linux. A target with
  `waiting: true` names a landed change still missing from the kit. It can
  put a gap on hold without triggering a run on the old compiler.

Before dispatch, pass the affected `targets` array as one JSON argument to
`hirsel-discover --rollout-json '…'` under the same publication lock as the
renderer. This updates only `opportunities.json`. Normal discovery reads
unresolved targets from that file and publishes both JSON and Markdown.
Keep that file across ticks alongside the original evidence.

`pending` preserves each superseded measurement with its `stale_reason`,
outside the active peer and tail rankings. An admitted rerun must match the
target revision, compiler and suite inputs, workload identity, metric,
direction, unit and peer. Failed, missing or mismatched rows leave the gap
pending. A noisy persisting gap appears in `unqualified`. A qualified rerun
refreshes the active factor or moves the gap to `retired` with both samples
when Hirsel wins or the ratio falls within the existing 0.5% parity band.
