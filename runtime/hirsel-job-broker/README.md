# Job broker

The root side of a Compute worker. It runs one
[job launcher](../hirsel-job-launcher/README.md) per attempt, so the network-facing worker
never holds root, a publisher identity or the Depot signer. Linux only.

One image has three modes.

```text
job-broker serve SOCKET CONTROL_UID JOB_UID SHIELD LAUNCHER LAUNCHER_SHA256 \
    BUILD_SOCKET BUILD_PUB_UID BUILD_WORKER BUILD_SHA256 \
    RELEASE_SOCKET RELEASE_PUB_UID RELEASE_WORKER RELEASE_SHA256 TOOLCHAIN \
    TEST_SOCKET TEST_PUB_UID KIT TEST_WORKER_SHA256 HIRSEL_SHA256
job-broker request SOCKET build|r1build|test|probe-build|probe-test ID LIFETIME_MS LIMIT \
    CPU MEMORY TASKS SCRATCH TESTS TEST_BYTES TEST_INODES
job-broker request SOCKET record ID
job-broker request SOCKET status|drain
job-broker publish SOCKET build|test OUTBOX|- -- PUBLISHER ARG...
```

* `serve` runs as root in the launcher's delegated cgroup. Its working directory is the
  root-owned 0700 directory that holds the attempt records. Only CONTROL_UID may connect. Others are
  disconnected without a process. 256 connections are served at once, and later ones wait.
  Before it listens, `serve` creates the job delegation root under its own unit's cgroup and
  exits 78 if it cannot. The name is `hirsel-` and the SHA-256 of the working directory's
  absolute path, without a newline. That directory and each job's group are root-owned with
  mode 0711, so the Compute worker can read the usage of a group it can name, but cannot list
  or change anything there.
  Write `-` for a role's socket to disable that role, and for TOOLCHAIN when neither
  build worker needs one. The shipped build worker needs it for every request. Paths and
  pins follow the launcher's rules.
* `request` is what the Compute worker runs, as CONTROL_UID. SOCKET must be absolute. It
  writes byte 1 once the launcher holds the shared lease, reads a u64 length and the
  request from standard input, then writes the broker's last packet. Closing it cancels the
  attempt. It exits 0 with an answer, 75 without one, also when the broker cannot start
  a process for it, and 78 for bad arguments.
* `publish` runs as that role's publisher account and starts PUBLISHER once per result. The
  test role then writes the checked result to `OUTBOX/ID` for the Compute worker. A build
  has no outbox because its result is the signed Depot record.

## Answers

An attempt or `record` answer is tag 6, the launcher's exit status, the record size and the
record. A worker may trust a status of 0 only when the record also carries both of the
launcher's checkpoints. `status` and `drain` answer tag 7, whether `box.cordon` exists,
for `drain` whether the exclusive lease was free, and then the machine's holder. Ask for
`drain` only with nothing in flight.

| Holder | Meaning |
| --- | --- |
| 0 | Free. Running jobs share `compute.lease` and count as free. |
| 1 | `box.cordon` exists, whether or not someone also holds the lease exclusively. |
| 2 | Someone holds `compute.lease` exclusively. |
| 3 | The state could not be read. It is not free. |

The broker reads the holder from `/proc/locks` and never takes the lease for it, so an
attempt at the exclusive lease cannot fail because of a reading. `drain` does take the
lease for a moment, after it has read the holder, and a reading in that moment is 2.
One row that shows an exclusive holder is enough for 2. For 0 the broker needs two copies
of the table without one. Locks on other files cannot disturb this while the table is at
most 3840 bytes, about 65 locks, because the kernel then gives each copy in one read.
Copies of a longer table must be equal. The broker tries for two seconds, then answers 3,
so a long table that never rests can still be unreadable.
The table hides holders from other PID namespaces, so the broker must run in the host's
first one. SHIELD must be on a local file system whose device number in `/proc/locks` is
the one that `statx` gives, as on ext4, XFS and tmpfs. Otherwise the holder is 3.

`probe-build` and `probe-test` run the build or test role exactly as `build` and `test` do.
Use them to ask whether that role refuses a request meant for the other one. The launcher
exits 76 when it does. The broker then removes the record that this probe created, after
reading it for the answer, so repeated probes leave nothing behind. A probe that ends any
other way keeps its record, and so does every `build`, `r1build` and `test` attempt,
whatever its status. No request can remove another attempt's record.

The broker validates the resource and test directory arguments by the launcher's rules and
sends them in order to the launcher. CPU is in millicores, memory and scratch in bytes, and
tasks include descendants. Pass `0 0 0` for a job without test directories.
LIMIT also caps every file the job writes, so a test attempt needs room for the Exec helper
of about 1.4 MB that the test worker writes first and for the native test binary it links,
not only for its result. A valid test sent with a smaller LIMIT, such as the 64 KiB of the
Compute worker's role probe, ends with status 75, one checkpoint and no resource tag. Nothing
in the answer names LIMIT. The Compute worker passes the launcher's maximum for tests and
checks the result against the declared bound itself, so its callers cannot meet this.

## Build

From the checkout root, with `RT_BUILD` from `hirsel build hirsel-runtime-build`:

```bash
shared=(runtime/hirsel-serving-linux/{*,platform/linux}.hirsel runtime/hirsel-linux-custody/*.hirsel runtime/hirsel-rt-host/native/linux_amd64.hirsel
    runtime/hirsel-rt-tls/bare/sha256.hirsel
    runtime/hirsel-launcher-shell/linux/resolver{,_abi,_image}.hirsel
    runtime/hirsel-launcher-shell/native/{resolve_names,seat_rights}.hirsel runtime/hirsel-job-launcher/*.hirsel)
"$RT_BUILD" --runtime-build --emit=obj --target=linux-x86_64 "${shared[@]}" >"$out/launcher.o"
"$RT_BUILD" --runtime-build --emit=obj --target=linux-x86_64 "${shared[@]}" \
    runtime/hirsel-job-broker/*.hirsel >"$out/broker.o"
cc -pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_job_launcher "$out/launcher.o" -o "$out/job-launcher"
cc -pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_job_broker "$out/broker.o" -o "$out/job-broker"
```

The `host` mode of the [native driver](../hirsel-native-tests/README.md) runs these laws
each night. They cover the lease holders, who may connect, the connection limit and the
wait for a publisher. They need no privilege. The second run is in another PID namespace, so the
host must let users create one. A container has its own and serves as well.

```bash
"$RT_BUILD" --runtime-build --emit=obj --target=linux-x86_64 "${shared[@]}" \
    runtime/hirsel-job-launcher/tests/laws.hirsel runtime/hirsel-job-broker/*.hirsel \
    runtime/hirsel-job-broker/tests/laws.hirsel >"$out/broker-laws.o"
cc -pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_job_broker_tests "$out/broker-laws.o" \
    -o "$out/broker-laws"
mkdir "$out/seen" "$out/hidden"
(cd "$out/seen" && ../broker-laws)
(cd "$out/hidden" && unshare --user --pid --fork --mount-proc ../broker-laws hidden)
```
