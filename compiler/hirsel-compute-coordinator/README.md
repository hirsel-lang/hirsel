# Compute coordinator

The HTTPS service behind `hirsel.ai/compute@1/session`. It takes `LISTEN_ADDRESS TLS_NAME`.
It places each declared attempt on one approved
[Compute worker](../hirsel-compute-worker/README.md) and returns that worker's checked
result. It holds no signer and no Depot token.

A declaration is rebuilt from the coordinator's own `config`, so a different caller, kit,
generation, signer, trust bundle or limit is refused before any worker hears of it. The
bearer decides the role. A worker is used only while it names itself and the approved
generation.

`config` holds the remote client's approved set (`compiler`, `kit`, `generation`, `caller`,
`principal`, `profile`, `isolation`, `roots.pem`, `compute.addr`, `compute.name`,
`build.key`, `test.key`), plus:

* `chain.pem`, the service's certificate chain.
* `workers`, one worker name per line, up to `workers` (default 32), with `NAME.addr` and `NAME.name` for each.
* Optional [`compute.json`](../../docs/spec/compute.md#service-settings) for placement, pricing, retention and deadlines.
* `release.policy` and `release.audience`, only when release builds are allowed.
* `observe.role`, `policy` and the `rollout` mount, only to write
  [observations](#observations).

`feed` is the controller's `STATE/identity` directory. The coordinator replaces
`totals.json` there every two seconds. `cpu_ms` and the `first_byte`, `transfer`,
`compute`, `verify` and `drain` summaries are not measured and stay zero.

```bash
hirsel build hirsel-compute-coordinator --release \
    --grant Args --grant Stderr --grant Clock --grant Random --grant Tasks \
    --grant ReadOnlyDir=config --grant Dir=feed \
    --grant "Net=Listen $IP/32 $PORT-$PORT;Connect $WORKER_IP/32 $WPORT-$WPORT;Tls $WORKER $WPORT-$WPORT Roots=sha256:$ROOTS" \
    --grant 'Secret:tls=file:tls.key tls_serve' \
    --grant 'Secret:builder=file:builder mac' --grant 'Secret:tester=file:tester mac' \
    --grant "Secret:link=file:link tls_send($WORKER)" -o compute-coordinator
```

The client may supply a typed `Resources` value in its configuration directory
as `resources.json`. For example, a test with 1500 millicores can request

```json
{"cpu":"1500","memory_bytes":"805306368","tasks":"16","scratch_bytes":"268435456"}
```

The client reads test parallelism, file count and safe grants from the selected
snapshot. The coordinator and worker check the declared minimum and compare
these fields with the actual upload. Single build partitions use the build
policy and their declared transfer bounds. The request and policy revision
enter the action digest. The coordinator and
worker validate each declaration against the same policy. Worker advertisements
carry the process incarnation and a sample sequence. Only a redeemed worker
credit authorizes source transfer.

## Refusals

An HTTP refusal carries a short plain-text reason, which the client prints after the
status. The reason is fixed text: it never quotes the request, a credential or another
caller's attempt. The client escapes anything outside printable ASCII, and prints the
status alone if the reason is missing, longer than 200 bytes or not UTF-8.

## Observations

With `observe.role` set to `coordinator-NAME`, the coordinator also replaces
`session.json` in `feed` every two seconds. The record is the `Session` type of
[`remote.observation`](../hirsel-remote/observation.hirsel), which the client shares.
It is bound to the selection in `rollout/active.json`, read before and after the round.

| Field | Source |
| --- | --- |
| `workers` | Each worker's answer to a pin probe. `run` is the worker's incarnation, not its process. |
| `running` | Attempts not finished or lost, including `Reserved` and unresolved ones, plus those of earlier coordinator processes that a worker still holds. |
| `waiting` | Attempts not yet assigned. |
| `crossed` | Real declarations refused because the bearer had the other role, both ways within 15 seconds. |
| `depot_unauthorized`, `depot_missing`, `depot_sha256` | Always `null`. The coordinator has no Depot access. |
| `holder` | One `{worker, state}` per entry of `workers`, in the same order. `state` is what that machine's broker read: `cordon`, `exclusive` or empty for free. Running jobs count as free. A client's record is always `null` here. |

A `null` field was not observed and never means zero. `transport` is `simulated` when the coordinator or any worker has a loopback address.

A round writes nothing if a worker is silent, on another generation or cannot read who holds
its machine, or if the selection changes, is fenced or names another policy or generation. The last record then
goes stale. The reason goes to stderr once.

So `running` is known from the first round every worker answers, also after a restart or a
crash. Every request to a worker names the coordinator's attempt epoch, and the answer to the
probe counts the attempts of earlier epochs that still hold room there: waiting for source,
running, or ended without proof that they drained. A worker that has heard a newer epoch
refuses offers and probes from an older one, so an offer sent just before a stop cannot add
to a count already given. Results of an earlier epoch are dropped once their job has drained,
because no coordinator can collect them.

## Attempts

Run one coordinator per identity directory. Before accepting requests it
advances and syncs `attempt-epoch` there. If that file is lost, the epoch starts again at 1
and the workers refuse the coordinator until they are restarted. When a worker refuses an
older coordinator epoch on `GET /v1/compute/pin`, it answers HTTP `409` with the
`hirsel-worker-epoch` header naming its seen epoch. The coordinator distinguishes older
epochs, generation mismatches, probe refusals and unreachable workers, logs each worker's
cause to stderr once per state change (and once when the worker becomes ready again), and
exposes the current waiting reason on `Queued` `Status` replies via the `hirsel-wait-reason`
header. After a queued job has waited ~5 seconds without starting, `hirsel-remote-client`
writes one concise `compute: waiting — <reason>` line to stderr and updates it only when
the reason changes. An authenticated client obtains
an attempt ID for its role with `POST /v1/compute/attempt` and a 16-byte nonce.
The issue expires if unused. The caller cannot declare a retired ID again.

A declaration carries the epoch of the rollout selection the client read. The coordinator
passes it on and does not judge it: the worker compares it when the job starts. A client
and coordinator from different declaration versions refuse each other, so replace them
together.

A declaration can return `Queued`. The client resumes the same attempt with
authenticated `Status` and can cancel a waiting request with `Cancel`. Placement
scans waiting requests in order, allowing a later fit past a temporary miss.
A scan asks each worker for a sample at most once and waits up to `coordinator_refresh_ns` (default 250 ms) for the
answers. It picks the tightest fit, then the lowest host, and charges each choice to
the sample. Workers are sent attempts in parallel, one at a time each, so a slow
worker delays only the attempts chosen for it. An attempt a worker gives up is
offered to the others at once.
Completed results carry the original declaration binding. The worker retains
the receipt through coordinator acknowledgement. Once a client verifies a
terminal result it acknowledges the ID at `POST /v1/compute/received`.
The coordinator keeps a result, and its history charge, for `result_ttl_ms` (default 35 minutes) after
publication whether or not it is acknowledged. After that `Status` answers
`Undecided`. `queue.json` reports the number waiting,
the oldest wait in milliseconds and the last limiting dimension or reason.

Attempts live in memory. After a restart a `Status` for an earlier attempt answers
`Undecided`, and the client reports it as unavailable without retrying.

When a worker restarts, its new process advertises a fresh `Ready.run` only after binding
its port and proving an uncordoned, empty broker drain. Once a probe asked after the
previous process's last answer succeeds from that new process, the coordinator ends any
`Running` or `Unresolved` attempts from the old process as `lost` (`occupied: false` in
`totals.json`, not counted in `running`). A lost attempt is final: it is never retried,
never reported as passed, and late results for it are refused. Silence or a broken
connection proves nothing and leaves attempts `unresolved`. While any worker has
`unresolved` attempts, the scheduler probes it at the normal interval even when no jobs
are waiting, and stops once none remain.
