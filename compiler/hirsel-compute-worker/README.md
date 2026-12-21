# Compute worker

The unprivileged daemon on each Compute host. It takes `LISTEN_ADDRESS TLS_NAME`, accepts
attempts from the [coordinator](../hirsel-compute-coordinator/README.md) and hands each to
the root [job broker](../../runtime/hirsel-job-broker/README.md). It writes the
qualification that [Fleet](../../core/programs/fleet/COMPUTE-VERIFICATION.md) reads.

`config` holds the coordinator's approved set, plus:

* `chain.pem`, the service's certificate chain.
* `depot.addr` and `depot.name`.
* `broker.socket`, the absolute path of the broker's socket.
* `worker.json`, with the cost vectors `build`, `test_cost` and `safety` and the counts
  `build_slots` and `test_slots`. JSON here is strict: every field is present and integers
  are strings.

`feed` is the Fleet node's `STATE/fleet`. The worker reads `capacity.json`, `cpu-pressure`,
`meminfo`, `incarnation` and `rollout/`, and replaces `qualification.json`. `outbox` is the
test publisher's result directory.

```bash
hirsel build hirsel-compute-worker --release \
    --grant Args --grant Stderr --grant Clock --grant Random --grant Tasks \
    --grant ReadOnlyDir=config --grant Dir=feed --grant Dir=outbox \
    --grant "Net=Listen $IP/32 $PORT-$PORT;Connect $DEPOT_IP/32 $DPORT-$DPORT;Tls $DEPOT $DPORT-$DPORT Roots=sha256:$ROOTS" \
    --grant 'Exec=exec.hdata broker' \
    --grant 'Secret:tls=file:tls.key tls_serve' --grant 'Secret:token=file:link mac' \
    --grant "Secret:cache=file:cache tls_send($DEPOT)" -o compute-worker
./compute-worker '--hirsel-exec=exec.hdata broker' "$IP:$PORT" "$NAME"
```

The first argument approves the Exec policy at launch. Without it the program exits 103.
The policy allows only the broker's client mode:

```hdata
exec_v1.Policy(profiles: [
    ("broker", Profile(
        image: "/usr/libexec/hirsel/job-broker",
        argv0: "job-broker",
        args: [[Lit("request"), Lit("/run/hirsel-job-broker/broker.sock"), Any, Rest]],
        env: [],
        dirs: [("work", "/")],
    )),
])
```

A build fixes the absolute path of the toolchain's `hirsel-exec-helper`. Build this program
with a toolchain installed at the same path on the worker host. The kit's `test-worker` runs
with the kit at `/kit`, so build it with the compiler at `/kit/hirsel`. With a missing
helper or a stopped broker the worker exits with `cannot reach the job broker`.

## Evidence

Every five seconds the worker writes `qualification.json`, or nothing if any fact is
missing. Fleet then sees the old one expire.

* `build_record` and `test_record` are the broker's current copies of the launcher's
  records, for attempts this process ran itself.
* `depot_verified` means the worker read the build's signed record back from the Depot.
* `wrong_role_refused` means the build role drained an accepted test request without
  publishing it. The worker makes this probe itself, once, on a passing test that follows
  a verified build.
* `drained` means the exclusive lease was free with nothing in flight, while the active
  selection is fenced.

The pin's `run` is the node's Fleet incarnation, and the worker exits when that changes.
Restarting it discards its evidence, so run a build and a test again.
