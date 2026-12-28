# MultiCut live harness

Runs `runner.cut_group_with` over real Directory Stores. Shards form a ring. Each transfer
debits one shard, crosses an ordered channel and credits the next. The debit and its stamped
outbox frame commit together. A credit commits with its transfer ID, so a repeated ID changes
nothing.

```sh
hirsel build tools/perf/multicut --release --package-store core/vendor --frozen \
  --grant Exec=host -o multicut
./multicut faults
./multicut bench 100
./multicut arm multicut-load 4 400
```

Each command writes one JSON row per result and exits nonzero when a check fails. Stores go in
`multicut-run/` under the current directory. `faults` and `bench` clear it first.

## Arms

| Arm | What runs |
| --- | --- |
| `baseline` | The ledger alone, with no stamps and no cuts |
| `multicut-idle` | Sends and receives through the cut member, with no cuts |
| `multicut-load` | The same, with a cut every eighth of the script while transfers are in flight |
| `restore-replay` | One cut halfway, then new Stores loaded from it, reopened and replayed |

`bench` runs every arm at 2, 4 and 8 shards, each in its own process for its own peak resident
size. One driver keeps four transfers in flight. Every sixteenth transfer is sent twice. Every
arm is compared with a second run that takes no cut, and with balances and IDs worked out from
the script alone.

## Faults

`kill-before-deliver` and `kill-after-apply-before-ack` start the harness again as a child. They
send it SIGKILL inside the delivery callback, reopen its Stores and retry from the outbox.
SIGKILL leaves the page cache, so neither case shows what a power loss leaves.

`post-cut-message-on-marked-channel` needs a member with two inbound channels. The ring gives
each member one, so no arm covers it.

## Not covered

- `member_op` is an injected callback over local shards rather than live multi-Place wire transport.
- `resolve_cut` is an injected function. It pins nothing in a Fleet Pack.
- `restore-replay` copies rows at the cut into new Stores. It is not a Pack restore.
- `Promotable` is reported as `not-run`.
- CPU time is not reported. `std.process.ChildUsage` has none, and `host.thread_cpu_ns` follows
  a thread while the driver can move between threads.
