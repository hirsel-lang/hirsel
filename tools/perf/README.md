# Fleet transport on Boat

Run the private transport check before starting Fleet services. Use a clean
development checkout and a native `hirsel-perf` built from that checkout. Its
`boat` Exec profile must pin a read-only Boat CLI image and use the shared
ledger's data directory. Pass only that profile. Set `data` to that directory
and `perf` to the absolute path of the operator binary.

```sh
export HIRSEL_MAX_JOBS=2
revision=$(git rev-parse HEAD)
hirsel build tools/perf/clients --release --frozen \
  --entry local/perf_clients@1/probe/main \
  --grant Args --grant Stdout --grant Clock --grant Random --grant Tasks \
  --grant 'Net=UdpBind 10.0.0.0/8 38221-38222;UdpSend 10.0.0.0/8 38221-38222;UdpBind 172.16.0.0/12 38221-38222;UdpSend 172.16.0.0/12 38221-38222;UdpBind 192.168.0.0/16 38221-38222;UdpSend 192.168.0.0/16 38221-38222' \
  -o target/fleet-probe
digest=$(sha256sum target/fleet-probe | cut -d' ' -f1)
install -m 500 target/fleet-probe "$data/fleet-probe-$digest"
(cd "$data" && "$perf" "--hirsel-exec=exec.policy boat" \
  --executor boat fleet-transport direct "$revision" "$digest")
```

The operator reserves two included default machines through the live ledger.
Each has a 300-second TTL, no injected environment, no snapshots, monitoring
disabled and Boat-only ingress. It checks the probe digest locally and on
both guests, then records distinct boot IDs, the sender route and endpoint
observations. The probe sends a random 32-byte challenge directly between
private IPv4 addresses. Only supervision and evidence use the Boat API.
The receiver waits up to 16 seconds and each sender waits up to 3 seconds.
Use `overlay` instead of `direct` for a separate WireGuard probe. Both
directions must use the requested interface. No other transport can turn a
failed direct probe into a pass.

Success requires matching challenge digests at both endpoints and a failed
second exchange after the only listener exits. Exit 75 indicates unavailable
capacity or transport. A failed launch, incomplete observation or unconfirmed
deletion cannot pass. For a pending erasure, check the operation with
`boat --no-update --json deletion status OPERATION_ID`. A completed operation
must match the guest ID. Reservations without confirmed cleanup remain
charged until expiry.

Direct UDP remains blocked until a fresh direct exchange and withdrawal
pass. The `relay`, `mixed`, `degraded` and `shared` admissions report their
own missing private carrier or fixture before reserving any machines.
No topology inherits another's result. A transport check gives no verdict
on enrollment, recovery, co-located placement or installer qualification.

# Comparing variants with a parent

`hirsel-perf bracket DIR --host HOST` compares one to three variants with their
common parent on one benchmark host, in one exclusive window of at most 20
minutes. `DIR` is below the ledger's data directory and holds:

```text
plan.json
bundle/arms/ARM/EXE         the executables, the same names in every arm
bundle/arms/ARM/EXE.json    what `hirsel build --release --json` printed for EXE
bundle/inputs/              files the cases read
```

A compiler kit goes in whole, for example as `arms/ARM/kit`. Its `record.json`
stands in for the build response.

```json
{"id": "dispatch-1", "cpus": "2", "rounds": 8, "wait_s": 3600, "budget_s": 1200,
 "arms": [
  {"name": "parent", "commit": "FULL_SHA", "landed": 1797938222},
  {"name": "variant", "commit": "FULL_SHA"}],
 "cases": [
  {"name": "records", "exe": "reader", "args": ["-"], "stdin": "records.txt",
   "want": "SHA256_OF_EXPECTED_STDOUT", "metric": "cycles", "limit_s": 60}]}
```

The first arm is the parent. `landed` is a Unix time and is left out for a commit
that has not landed. `want` comes from an independent answer, not from an arm.
`metric` is `cycles` or `wall`. A case can name a directory of `inputs` in
`copy`, which each run gets a fresh copy of, and in `then` a program the timed
command writes, whose output is checked instead. Set `library_change` when the
arms are meant to differ in source as well as compiler.

The host needs `~/.local/bin/box-lock`, `perf` and the Kiln executor, and must be
one that `box-lock -x` admits. The window waits up to `wait_s` for the lock,
stops the executor, waits for a load below 1 and runs each case as `P V1 P V2 P`
with the variants rotated every round. It restores the executor and removes its
files on every exit, and a timer on the host restores the executor if the window
itself is lost. A block during which another compiler process appears is discarded
and run again once that process has ended; the report counts these and names the
first. A block that no longer fits the budget does not start.

`report.txt` gives each variant's change with a confidence interval, corrected for
the number of variants. A change is `inconclusive` when it is within the
parent's own spread or its drift across the window, or when there are too few
rounds: one variant needs six, two need seven, three need eight. Include a byte
copy of the parent as a variant to check the host.

Nothing is scored when an arm lacks its build record, was built with other
settings, is not the file its record names, or gives a wrong answer. Exit 75 means
the host was busy and nothing was compared. `raw.tsv` keeps every run. Without
`--host` the command scores that file again. Use a new `DIR` for each window.
