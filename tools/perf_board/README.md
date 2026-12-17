# Performance feed

On the controller, book ordinary attempts with
`perf_board.store.Store.schedule(catalog, suite, shard, commit, host_class, generation, slot)`.
When the scheduler owns the attempt UUID, use
`Store.register_ticket(catalog, attempt_id, suite, shard, commit, host_class, generation, slot)`.
Re-registering the same UUID with identical booking arguments preserves the original
claim and lease. The optional `host_id` and `cohort` bind the acquisition to a
reservation. Registration also accepts `retry`, `lease_until`, and `ancestors`
(the selected commit's known first-parent ancestors).
A worker claims the booking with `tools/perf-board claim SUITE SHARD COMMIT`.
Supply `--host-class` or `--attempt-id` to select a particular booking. Use
`--diagnostic` to request an explicitly pinned manual ticket. The controller
can call `Store.claim` with a UTC `lease_until` when dispatching directly.
Use `Store.terminal(attempt_id)` to read `open`, `finished`, or `fenced` and the
received sample event IDs. Call `Store.fence(attempt_id, reason)` before
registering a replacement with a fresh UUID and increasing `retry`.

Both CLI commands accept global `--state PATH` before the command name.
The default is `~/.local/share/hirsel-perf`. Claim reads `catalog.json` in
that directory unless given `claim --catalog PATH`. Submit loads the booked
revision from SQLite. By default the principal is the local effective user.
A trusted controller or restricted SSH command can prebind `--owner NAME`.
The restricted command must supply its own principal, state and action.

## hirsel.perf/1

Send a single UTF-8 JSON object to `tools/perf-board submit` on stdin. Keep
the event UUID and exact bytes until the receiver acknowledges or returns a
validation error.

Every event requires these fields.

| Field | Value |
| --- | --- |
| `schema`, `kind` | `hirsel.perf/1` and `sample`, `finish`, or `check` |
| `attempt_id`, `event_id` | Ticket UUID and producer-chosen event UUID |
| `suite`, `shard`, `commit`, `catalog_revision` | Exact values returned by claim |

A sample has `row`, `engine`, `contract`, and the ticket's `cohort`. Its
`host` object has `class`, `id`, `cpu_model`, `core_kind`, `cpus` (an object
of CPU-number lists by role), `kernel`, and `environment` (a SHA-256 digest).
Its `pins` maps component names to lowercase Git SHAs or SHA-256 digests.
It has `started_at`, `measured_at`, `rounds`, `failures`, `status`, `evidence`,
and `metrics`. Evidence is a path relative to the controller artifact root
or an allowlisted HTTPS URL. Each metric is an object with `value` and `unit`.
An ok sample includes at least one catalog metric. It omits unavailable
metrics so validated observations can publish on their own.
Status is `ok`, `failed`, `refused`, or `not-run`. Supply `reason` and an empty
metrics map for non-ok status. For an unmeasured sample, use null
`measured_at` and give a terminal `finished_at`. A sample may carry an
optional `identity` with its measurement receipt's comparison fields.

A finish has `finished_at`, `disposition`, and `sample_event_ids`. Supply a
`reason` for any disposition other than `ok`. Finish accepts the sample
statuses plus `timed-out`, `deferred`, `deferred-capacity`, `not-ready`, and
`lost`. Use RFC 3339 UTC timestamps. The acknowledgment names the attempt
and event and lists `missing_delivery` IDs declared by finish but still
outstanding. A valid sample publishes independently of finish.

A check carries the declared `subject`, `observed_at`, `started_at`,
`finished_at`, `checked`, `expected`, `outcome`, `first_error`, `evidence`,
and `complete`. Its suite is the correctness job. Expected work, first
error, and start and finish times can be null when unknown or inapplicable.
Pending and running checks have no finish time. A terminal event for each
declared subject closes the attempt.

## Catalog

The catalog revision is the SHA-256 digest of its canonical JSON. A catalog
has `hosts` keyed by host class and `suites` keyed by suite. The host-class
objects constrain booked sample host fields. Optionally add
`evidence_prefixes` containing HTTPS URL prefixes ending in a slash.

Each suite contains its `owner` principal and `shards`. Each shard specifies
its `kind` and eligible `hosts`. A `perf` shard accepts sample and finish
events and declares `rows` keyed by row ID. A `check` shard accepts check
events for its nonempty list of distinct `subjects`. Each perf row provides a `contract` SHA-256,
required `rounds`, `engines` and `metrics`. An engine maps required pin names
to exact digests or null if the pin varies with the acquisition. A metric
declares its `unit`, `direction` (`cost` or `rate`), `aggregation`, and flags
`integer` and `zero`. A row can narrow `hosts` and allow a nonzero maximum
number of `failures`. The catalog controls which rows and arms a ticket
accepts. Each producer owns the evidence that proves its measurement and
oracle.

## Publication and alerts

`Store.board_snapshot(catalog=None, *, db=None)` reads one SQLite snapshot. Pass the
open connection from `Store.snapshot()` to read `Store.check_status(db=db)` in
the same transaction. A correctness writer can call `Store.enqueue_page(db)`
in its transaction. Pass the installed catalog to include expected perf
scopes before their first claim. Each
scope gives its attempt, terminal delivery and arm coverage, and rows keyed by
catalog row. Each row gives its policy and arms keyed by engine. An arm has
`current` and `last_eligible` records. Those records carry the original
`sample`, `arrived_at`, an `eligible` publication flag, and per-metric
`comparisons`. A comparison names its `verdict`, frozen `anchor` value and
attempt, `advances_anchor`, and `trend` and `trend_count`. Positive trend is
worse regardless of metric direction. Use `arm.metrics[metric]` for the current
and last-eligible records for that metric. A metric
omitted by an arm has a null current record and can retain its previous value.
Match peers using the sample's attempt, cohort, full host, contract and metric.

The snapshot includes the publication `generation`, `active_alert_ids`,
`active_alerts`, pending transition `alerts` ordered by ID, and
`acknowledged_alert_id`. Call `Store.acknowledge_alerts(through_id)` after
durably exporting that prefix. The renderer owns the file replacement and
delivery deduplication by ID. Call `Store.acknowledge_page(generation)` after
the atomic page replacement. The snapshot's `rendered_generation` tracks the
last acknowledged generation. An older acknowledgment leaves newer work pending.

Mark a timeout with `Store.fence(attempt_id, reason, disposition="timed-out")`.
Terminal lookup includes `missing_delivery` and `missing_arms`. A fenced or
superseded ticket can still append history. An ordinary claim freezes eligible
first-parent anchors. If the scheduler leaves `ancestors` unset, the store
checks first-parent ancestry in its checkout. Call
`Store.reanchor(suite, shard, host_class, generation)` when changing ancestry.

Catalog rows may declare `comparison_pins`, `required_peers`,
`receipt_identity`, or `seed_samples`. A metric may declare `trend` or a
`gate` with `percent` (exclusive), `increase` (inclusive), `minimum`,
`maximum`, or `guard_b` (the cycles metric used with the instruction
threshold). Gate values live in the catalog.

## External suites

`render.publish` adds two sections that read result files from `STATE`. Each
section reports nothing it cannot check. An absent file is shown as
unmeasured, and a result that fails a check is refused, never shown green.
A refusal withholds only what failed. A timed run's host must not be one that
`STATE/deployment.json` lists in `shared_hosts`. A deployment that lists none
clears no host.

- `STATE/speedtest/results.json` (`hirsel-speedtest/results/1`): vx-lang/SpeedTest
  at its pinned commit. The Benchmarks Game (10 tasks) and benchLANG (7 tasks)
  get separate tables of Hirsel against Rust and, when Vx has a verified result,
  Vx. The run needs one isolated host with pinned CPUs for every subject. A
  group's suite score appears only when every task of the group has the ratio.
  mandelbrot is checked exactly at n=200. At n=16000, the page reports the bytes
  that differ from the C output.
- `STATE/kyber/<tier>.json` (`hirsel-kyber/results/1`), with raw archives under
  `STATE/kyber/`: reylosql/kyber at its pinned commit. Each of `hosted` and
  `self_hosted_paired` gets one table per workload. A `local_functional` run is
  never shown as a timed score, and no row compares machines.

`speedtest.check` and `kyber.check` apply the hirsel-benchmarks validators'
rules. Keep the two in step: with `HIRSEL_BENCHMARKS` set to that checkout,
`tools/tests/perf_board_suites.py` runs both Kyber validators on one case table.
Kyber's `reply_to_board_ms` and `reply_to_last_room_ms` are signed deltas (an
observer can see a result before the writer sees its reply), so they may be
negative but must be finite and ordered.

## Correctness jobs

`tools/perf-check-worker --manifest` emits jobs, build inputs, wall budgets,
cadences and a catalog keyed by placement. Supply the real host classes and
owners when composing the controller registration. A correctness shard uses
`{"kind":"check","hosts":["class"],"subjects":["package/archive"]}`.
Performance shards publish samples and finish events. Check shards publish
one terminal check per subject. The receiver closes the check attempt after
all its subjects have a terminal receipt.

A `check` event carries `subject`, `observed_at`, `started_at`,
`finished_at`, `checked`, `expected`, `outcome`, `first_error`,
`evidence`, and `complete`. Use UTC and null for an unknown start or
expected work. Pending and running checks have a null finish. A full red
can be complete. Timeouts and deferrals leave the prior completion time
intact. `Store.check_status(db=None, *, job=None)` returns the latest
status for each job and subject, with its prior or current completion time.
Pass the caller's open store snapshot to read both boards consistently.

The worker reads the dispatcher request as its last argument. It uses the
booked artifacts and emits through `HIRSEL_PERF_EMIT`, or through the
local receiver. The nightly law manifest shares a UTC slot across lock
checks, workspace batches and external cohorts. It keeps a receipt per
package and freezes the prior fully green ancestor for that slot. A
`boat-law` reservation ships selected sources, baseline locks and the RE
toolchain through the shared law admission. The separate VOPR owner keeps
its seed and receipt ledgers.
`tools/perf-check-vopr --state STATE --evidence-prefix PREFIX RECEIPTS`
imports full-scope receipts with exact executed seed counts. The page
marks VOPR stale, with the date and commit of the newest receipt, when that
receipt is more than 26 hours old: the owner stopped delivering receipts
here, and its last verdict is history.

The controller publishes `PERF.md` from the active correctness catalog and the
latest nightly receipt. Historical comparisons and alerts remain readable in
the store.

### Law timing evidence

`HIRSEL_LAW_REPORT` selects an append-only diagnostic file for one invocation
(`tests.jsonl` or `repeat.jsonl`). Read complete lines in file order. A torn
tail leaves the run incomplete. Only the single v2 envelope with `result.tests`
supplies a verdict. After it, the file may hold only completed records of phases
that enclose the report, such as `test_planning` and `request_setup`; a second
envelope, a task event, a phase start or any other record there invalidates the
file.

`law_report.verdict` classifies each `result.tests` row once, at that boundary,
in `Summary::from_rows` order: `not_run`, `timed_out`, `incomplete` (simulation
outside its wait), `stopped` (an executed row with no `wall_ms`: the launch
stopped before the body ran), `failed`, `cached`, `passed`. The row's `source`
(`executed`, `cached` or `checked` for a refusal case) is its provenance. Only
an executed `passed` or `failed` row ran a body. A row with an unknown source,
a missing `passed`, or an executed pass without wall time invalidates the file.
The law receipt, the run log, workspace red labels and the durable S4 counts
all read these verdicts. Only `failed` rows are named failures. Every other
non-passing terminal leaves the receipt incomplete or timed out, so missing
evidence is never green.

Each `scheduled` array assigns task IDs from `first` in selection order, including
the seed, engine and workspace member where applicable. An empty array records
zero selections. Before the plan arrives the selection is unknown. A staging
`cache_hit` can precede scheduler admission. Task events record `started` and the
outcome source (`cached`, `executed`, `checked` or `stopped`) as work happens.
A fail-fast skip records `not_run`. Missing starts alone prove no skip.

Each parent `begin` and completed `phase` pair shares a `span`, `pid` and
monotonic `start_ns`. A worker cites its parent `worker_process` span as
`worker`, linking its startup and body records to that launch's task even when
timestamps tie. Only a body begin records guest entry. Unmatched starts stay
visible and contribute no duration until a matching end supplies `end_ns`.

A phase that performed compiler Store operations has a `store` object. Its
`hit`, `miss`, `error`, and `write` entries each have a `count` and the sum
`elapsed_ns` for that outcome. Operations belong to the innermost active phase
on their thread. `slowest` holds up to 32 reads in descending duration order,
each with `outcome`, `start_ns`, and `elapsed_ns`. An omitted `store` means zero
operations. `core/tools/law_report.py` folds repeated instances of the same
phase by adding the totals and keeping the 32 longest reads across them.
Exclusive wall time still comes from the union of the phase intervals.

## Retention

`Store.prune(rows_days=30, evidence_days=7, evidence_root=None, now=None)`
expires unreachable history by controller arrival time. The evidence directory
defaults to `STATE/evidence`. It retains the latest attempts and visible values,
their frozen anchors, open incident evidence, and seven compatible distinct
acquisitions for trend metrics. It retires a sample's payload while keeping its
event ID, byte digest, and delivery identity for replay. The transaction that
retires database rows also queues evidence removal. File removal rechecks for
references after commit and handles regular files under the controller's
evidence root. HTTPS evidence stays with its owner.

## Advisory measurements

The required compiler tests are `core-check-corpus` and `core-front-edit`.
Run `check-cost.py` and `front-cost.py` outside qualification to acquire
physical cost reports with release compiler inputs. A ceiling overage
appears in `COST_REPORT.findings`. Keep the original executed report
and its host and toolchain identity. The starter LLVM build records
`STARTER_RSS_REPORT` with its 2 GiB limit and observed peak. Only a
fresh release-profile execution gives a new physical sample.

`tools/perf-advisory artifact-bytes` reads one already-materialized artifact
and verifies the supplied SHA-256. Its canonical output can travel with the
original producer envelope in a staged observation directory.
`tools/perf-advisory bisect` reads `observations/<commit>.json` and
`outputs/<output-sha256>` there. It verifies the first-parent selections,
source trees, comparison contract, configured target, action and original
output identities. The directory must come from the operator's qualified
producer namespace. The tool reads staged data and does not request builds,
launch Boat or write to a remote cache. A missing original or output leaves
the range unresolved.

## Passive nightly comparison

Set `HIRSEL_PERF_NIGHTLY_SHADOW=1` on the existing scheduled run to opt in.
Its command is `HIRSEL_PERF_NIGHTLY_SHADOW=1 tools/perf-nightly run STATE`.
Do not start a second run. Unset the variable to disable observation.
Qualification and manual admission ignore it.

On a changed-input night the observer uses time remaining before dispatch to
freeze a hypothetical change mask, reasons, source fingerprints, plans,
policy and history in `STATE/nightly-shadow/<night>.json` and atomically
updates the `STATE/nightly-shadow/latest.json` pointer. A separate process
checks that snapshot's digest after scoring, atomically replaces the night's
file with the final comparison, and updates `STATE/nightly-shadow/latest.json`.
`latest.json` may point to a frozen file; a frozen file alone is incomplete,
and a completed comparison has `phase == "compared"` matching the night date.
`freeze()` resolves prior anchors strictly by `anchor.night`. Observer failures
go to `STATE/nightly-shadow/failure.json` when writable. None of these files is
a ledger input.

The scheduled five-kit run remains authoritative. Missing evidence forces
`FULL`. In particular, current pair v2 and build receipts lack attestations
for the generated input closure and the measurement host's external tools
and libraries. Expect a FULL-only, inconclusive comparison with those
receipts. The observer never obtains additional measurements or builds.

`actual_work` counts build invocations and leases evidenced locally, sealed
pairs and measured rows. `projected_savings` counts hypothetical skipped
eligible rows only. A skip refers to the original HEAD, receipts and restore
time. It earns no credit and cannot update the ledger. `reference_diffs`
compares a private full replay to the actual record. `field_diffs` compares
the candidate with that authoritative night. `selected_diffs` checks the
selected comparator outputs separately. Empty and FULL masks, non-complete
nights and missing proof cannot establish subset equivalence.

Run `python3 tools/tests/perf_shadow.py` for the offline 32 masks and controls.
The offline fixtures supply the missing input evidence. Even clean skipped
rows change measurement counts, freshness or provenance.

## Nightly i9 pairs

The `hirsel-perf-nightly` timer starts `tools/perf-nightly run STATE` on the
controller at 18:30 UTC. One run plans, measures and records one night.
`STATE/nightly/` is the ledger; the box holds no state. BASE is the head of
the last `complete` or `rebased` night and HEAD is `origin/main`. Runs are
single-flight under `STATE/nightly/runner.lock`. Under that lock `run` and
`qualify` first fast-forward the controller checkout to `origin/main` and,
when it moved, re-execute from it once: HEAD's kits are always checked by
validators at least as new as their producer. A night whose HEAD equals BASE
records `unchanged` and builds nothing. A HEAD whose kit trees are byte-identical to
BASE's stored kits also records `unchanged`: Kiln serves the unchanged kit
actions from its cache and the box is not used.

The planner builds the `board-awfy`, `board-langarena`, `board-frames`,
`board-cross-place` and `board-core-std` kits at release, remote-only, from a worktree of the controller checkout. It
pins each kit's source commit, Kiln action, original execution, manifest and
tree digest, then stores the kit read-only under `STATE/nightly/kits/`. A
HEAD whose kits fail the A/A self-check records `invalid-input`. A stored
BASE kit that no longer matches its pins also records `invalid-input`.
BASE may omit the cross-place or core-std kit. If a family is absent or
its authenticated kit uses an incompatible method, preflight names the
affected rows and the reason in `missing_base`. Both arms report those
rows as `incomparable` without timing them. The board shows the reason
and counts admitted rows in that family as stale without a strike.
Missing results or zero admitted comparisons make the night `producer-failed`.
The ledger keeps the original denominator and the valid comparisons.
A missing row retains its admission and the previous BASE stays in force. Five plans alternate AB and BA order and
use the `kiln-language` CPU 4 reservation from `STATE/deployment.json`.

The planner stages the tools and plans on the box over ssh and preflights
every plan there. Immediately before dispatch, it fetches `origin/main`
and fast-forwards the controller checkout. A dirty checkout or a checkout
that cannot fast-forward stops dispatch. A fresh Python process loads the
controller at the fetched commit under the same runner lock. If the commit
changed since staging, the process stages that commit's tools in a separate
directory and repeats the box preflight before running `tools/perf-i9-lease
windows`. Each window takes the
shared box lock, checks the local executor registration, and asks NativeLink
to stop assigning new actions to that worker. Running actions finish.
Measurement starts only at zero actions and load1 below 1. The drain wait
ends after ten minutes or at the last start time, whichever comes first.
The worker resumes dispatch between windows and on errors or timeouts. A
host-local systemd watchdog armed before the drain restores dispatch if the
lease process dies. Drain and measurement share the existing 20-minute
lease budget.

Each window seals its acquisition and restoration receipts. A later window
on another boot or environment stops the night as `infrastructure`. The
planner fetches the sealed pairs and records the night, including the outcome
and reason for a night that cannot be recorded as measured.

Frames is 12 rows here and nowhere else. Its latency percentiles report
both driver work and scheduled arrival through driver completion. The
deadline count uses the latter, and a missed arrival means the client
started at least a full frame period after its scheduled arrival.
Compute rows flag retired-instruction growth above 2% in all five pairs.
Their A/A instruction spread must be at most 1%.

A suspect is a metric over its bound in all five pairs; the night record
keeps every suspect, ranked with count rows first, and the page shows the
first ten with the number left out. Two diagnostics sit beside the suspects
and never gate. Partial agreement is a metric over its bound in four of
the five pairs. Drift sums a metric's nightly readings over the trailing
run of comparable nights, at most 14: each night complete, one calendar day
after the previous, based on the previous night's head, on the same host
and environment, with the row measured under the same contract and
admission. A rebase, an incomplete or missing night, a missed row or a
requalification starts a new run. Drift is reported when the sum exceeds
the larger of the gate bound and sqrt(n) times one night's A/A spread.
Each entry carries its support, bound and A/A spread.

The record counts rows by family: admitted at the start of the night, and,
on a complete night, measured, stale, failed, retired, and produced without
admission (uncovered). A night that measured nothing says it has no
regression verdict. Beside it the page shows the newest complete night as
`Last valid`: its head SHA, the restore time of its last pair receipt, its age,
and `stale` past 72 hours. The tables reuse that night's values and say so;
reuse is never a run or a measured row. A newest record more than two days old
is shown as `Nightly stale`. A flow table maps the profile's user flows to the
nightly families that measure them; a flow no family measures is `not nightly`
and names its producer directory (see Flow producers). `run` exits 0 for a
complete night and for a night with
no work (`unchanged`, `rebased`, `stale-admission`, `deferred-capacity`, or
a night another run recorded) and 1 for `producer-failed`, `invalid-input`,
`timeout` or `infrastructure`, so the timer unit fails.

A row joins the nightly set only
through three A/A windows: `tools/perf-nightly qualify STATE --rows PREFIX`
takes them from `origin/main` and admits each row under its noise bound.
`--windows 1` takes one proof window and admits nothing. `tools/perf-nightly
admit STATE ROW PAIR PAIR PAIR` admits one row from three sealed A/A pairs.
A changed environment or contract makes a row stale until it qualifies
again; it is never struck. A completed night with a failed admitted row
advances its failure streak, and the third such night evicts the row.

The service reads `HIRSEL_I9_HOST`, `HIRSEL_I9_SCHEDULER_ADDRESS` and
`HIRSEL_I9_LOCK` from its environment file. Templates are in
`deploy/perf-board/`.

## Flow producers

Four profile flows have no nightly family: cold install to first runnable app,
edit to diagnostic to live response, Wasm fresh start and reuse, and compile,
test and cache cost. `tools/perf_producers/run_flows.py` measures them and
writes one `hirsel-perf-flows/1` report per actual run (see
`tools/perf_producers/README.md`). `perf-nightly run` starts it once per
night on HEAD's installed toolchain, the one the night's cross-place kit
carries, so the flows never build a kit of their own. On a measured night it
runs in the wait before the 20:00 UTC prep deadline, bounded by the time left
and by 45 minutes; a night that ends sooner runs it before pruning its kits. A
night with no HEAD kit skips it. The run holds `STATE/nightly/flows.lock`, runs
three iterations in its own process group and is killed with that group at its
bound. A valid report is renamed atomically to
`STATE/flows/YYYY-MM-DDTHHMMSSZ.json`, named by the run's UTC finish time. A
timed-out, failed or refused run publishes nothing. Pruning keeps the 14 newest
reports and, for every flow, the newest report that measured it. Every attempt
writes `STATE/nightly/flows.json`, and the page shows its outcome under the
flow table. A run that reuses earlier results writes nothing; reuse is never a
run, and a flow run never changes the night's outcome.

The page shows each flow's metric medians from the newest report that measured
it, with the run count, the report's kit digest and finish time, its age, and
`stale` past 72 hours. A flow the newest report blocked keeps its last valid
values, labelled as reused, beside the block reason. A blocked flow with no
earlier measurement shows as not measured and is never counted as a bench. A
report outside the contract, including one whose sample count differs from its
runs, is refused on the page by file name. Flow values are never nightly rows.
