# Linux job launcher

The trusted local Compute launch boundary invokes `libexec/hirsel/job-launcher`
once per attempt. It owns the sandbox and stays alive independently of the
Compute worker until the child tree drains. Placement, credit accounting,
authorization, snapshot verification and recovery belong to Compute. The
launcher opens no listener and receives no signing key or Depot credentials.

## Installation

Run as root, with an empty environment, standard descriptors open and a
persistent root-owned 0700 working directory shared across attempts. Keep
the program and all launch arguments under operator control. Never derive
host paths, UIDs or pins from uploaded content. Use a cgroup v2 service with
`Delegate=cpu memory pids` and `DelegateSubgroup=hirsel-launcher`. Keep the
launcher outside the worker's failure and cancellation domain.

```text
job-launcher build   ID DEADLINE LIMIT CONTROL_UID JOB_UID PUB_UID SHIELD CPU MEMORY TASKS SCRATCH TESTS TEST_BYTES TEST_INODES WORKER WORKER_SHA256 [TOOLCHAIN]
job-launcher r1build ID DEADLINE LIMIT CONTROL_UID JOB_UID PUB_UID SHIELD CPU MEMORY TASKS SCRATCH TESTS TEST_BYTES TEST_INODES WORKER WORKER_SHA256 [TOOLCHAIN]
job-launcher test    ID DEADLINE LIMIT CONTROL_UID JOB_UID PUB_UID SHIELD CPU MEMORY TASKS SCRATCH TESTS TEST_BYTES TEST_INODES KIT TEST_WORKER_SHA256 HIRSEL_SHA256
```

* ID is the unique 32-character lowercase hex attempt name. DEADLINE is
  the original absolute Linux CLOCK_BOOTTIME deadline in milliseconds,
  at most 30 minutes ahead. LIMIT is 1 through 134217728 output bytes.
  CPU is in millicores. MEMORY and SCRATCH are page-aligned bytes. TASKS
  bounds all descendants in the job leaf. Use positive decimal numbers
  without leading zeroes. A missing or unrepresentable bound refuses the job.
* TESTS is how many tests this job runs at once, at most 256. Each gets its
  own tmpfs of TEST_BYTES page-aligned bytes and TEST_INODES inodes, from 2
  through TEST_BYTES / 4096. The mount root takes one inode. Pass `0 0 0` for
  none, which is the only value a build role accepts. The launcher refuses the
  job before offering its lease unless
  `SCRATCH + LIMIT + TESTS * TEST_BYTES <= MEMORY`. These arguments are not a
  host slot count and never take part in placement.
* Use distinct nonzero UIDs for the Compute worker, isolated job and
  selected publisher. Reserve the job identity until drain. Pass one
  connected private Unix SOCK_SEQPACKET channel per service, fd 3 for
  CONTROL_UID and fd 4 for PUB_UID. The launcher checks both with
  SO_PEERCRED. Select `hirsel-build-publisher.service` for build and
  r1build, `hirsel-test-publisher.service` for test. Configure distinct
  publisher identities and keep each service's rights confined to its role.
* SHIELD is the absolute directory containing the existing regular
  `compute.lease` for publisher and process custody. All workers on a host must use
  the same stable inode. Never remove or replace it. Create `box.cordon`
  there before draining, withdraw unspent credits and take the exclusive
  custody lease only after drain. Timing clients must hold it throughout a measurement.
  Ordinary jobs never acquire the measurement lock. Check for surviving cgroups. Clear
  the cordon after exclusive release, reconciliation and a fresh health check.
* Use absolute paths and lowercase SHA-256 pins. WORKER is a root-owned
  single-link 0755 native build worker. TOOLCHAIN is a root-owned read-only
  mount containing the pinned runtime and standard library. Either build
  role receives `--hirsel-dir=toolchain /toolchain --` for this mount,
  which is read-only, nosuid, nodev and noexec inside the job.
* KIT is a root-managed read-only mount with `test-worker`, `hirsel`,
  the matching toolchain, Exec helper and `exec.hdata`. Both images are
  pinned before admission and `/kit` is verified read-only inside the sandbox. Configure the
  Exec policy for `/kit/hirsel` with working directory `/work`. The test
  worker receives the single argument `--hirsel-exec=kit/exec.hdata hirsel`,
  so build it with `--grant 'Exec=kit/exec.hdata hirsel'`. Built with any other
  path it refuses to start, and every test ends with status 75.
  Give the job UID access to the private toolchain subtree on the mount.

## One attempt

Each control message is one binary byte in its own packet. Pass file
descriptors with SCM_RIGHTS. Use a new pair of channels for every ID.

1. The launcher takes a nonblocking shared lock and checks cordon before
   sending byte 1 on fd 3. Mint only after receiving this byte. A busy
   lock or cordon leaves zero headroom.
2. On redemption send byte 2 with exactly one sealed request memfd on fd 3.
   Transfer ownership and stop using its file offset. Required seals are
   WRITE, GROW, SHRINK and SEAL. Build accepts 1 through 134217728 bytes,
   r1build 194 through 33554432 and test 4 through 35651588. The launcher
   checks cordon again, exclusively creates and syncs the attempt record
   and its parent directory, then sends byte 3. A duplicate cannot activate.
3. Send byte 4 on fd 3 only for the pinned checkout. Keep the channel open.
   The launcher rechecks cordon at activation. A disconnect, further input,
   termination signal or timeout cancels a running child. Custody includes
   pidfd termination, reaping descendants and verifying an empty cgroup
   before removal. Uncertain cleanup stops publication and holds the lease
   for operator intervention.
4. Only a zero exit and a nonempty bounded result can reach fd 4. The
   publisher receives a 48-byte packet with little-endian u64 role
   (1 build, 2 test, 3 r1build), u64 deadline and 32 ASCII ID bytes.
   The three descriptors in order are the sealed request, sealed result
   and shared lease. Both data offsets start at zero. Verify the pair,
   role and action before signing. Test failures are carried in the
   checked result. Missing evidence cannot imply a pass. A test job that hit
   a cgroup limit is never published, even with a zero exit.
5. The publisher keeps its lease copy through publication and drain, even
   if its peer disappears. Close the copy without explicitly unlocking it.
   Reply with byte 5 and no descriptors only after verified completion.
   The launcher exits 0 on confirmed publication, 78 on initial refusal,
   76 when the job says that the request is for the other role, or 75 on
   any other unconfirmed completion. Loss of an acknowledgement conveys
   no retry authority.

Status 76 is the job's own exit status, passed on only after the job has
drained, its first checkpoint is synced and no cgroup limit was hit. Nothing
reaches the publisher. A failed launch, a timeout, a lost worker and every
other exit status give 75, so 75 never says why a job failed.

The persistent record named ID starts with three little-endian u64 words
for role, deadline and limit. Each synced ASCII `1` appended records a
checkpoint, first child drain and then publisher confirmation. After drain
a failed job, or any test job, with measured cgroup exhaustion instead appends
a one-byte
resource tag (1 for an OOM kill, 2 for PID exhaustion) followed by the
six-byte little-endian peak. This record never authorizes publication.
Fence old
launchers and reconcile incomplete records, leaves and publisher evidence
before reopening admission after restart. Never reuse consumed IDs.

The job starts in its own cgroup leaf and PID, IPC, UTS, cgroup, network and mount
namespaces. It receives stdin, stdout, a null stderr and an empty environment.
Before exec the launcher writes and reads back memory, zero swap, CPU quota
and task bounds, sets descriptor, file and core limits and mounts a private
tmpfs with SCRATCH bytes and one inode per 16384 bytes. A test may hold 4096
descriptors and a build 512. It binds a read-only native loader,
libc, libm, libpthread and libdl. Tests also have a private procfs, /dev/null, /kit and fresh /work.

With TESTS above zero, a test job also has `/tests/0` through `/tests/TESTS-1`.
Each is a separate nosuid, nodev tmpfs owned by the job UID with mode 0700.
Root owns `/tests`, so the job can count its entries but not change them.
The launcher mounts them before dropping privilege, and a failed mount stops
the job before exec. Their pages are charged to the job's memory cgroup. The
job's mount namespace holds the only reference, so they end with the job.

## Isolated qualification

From the checkout root with an empty output directory and a current runtime
compiler, run the custody, replay, framing, peer and lease laws.

```bash
"$RT_BUILD" --runtime-build --emit=obj --target=linux-x86_64 \
    runtime/hirsel-serving-linux/{*,platform/linux}.hirsel runtime/hirsel-linux-custody/*.hirsel runtime/hirsel-rt-host/native/linux_amd64.hirsel \
    runtime/hirsel-rt-tls/bare/sha256.hirsel \
    runtime/hirsel-launcher-shell/linux/resolver{,_abi,_image}.hirsel \
    runtime/hirsel-launcher-shell/native/resolve_names.hirsel runtime/hirsel-job-launcher/*.hirsel \
    runtime/hirsel-job-launcher/tests/laws.hirsel >"$out/laws.o"
cc -pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_job_tests "$out/laws.o" -o "$out/laws"
mkdir "$out/state"
(cd "$out/state" && ../laws)
```

For the full-system ARM64 law, use linux-arm64, add `tests/guest.hirsel`
and link with aarch64-linux-gnu-gcc and entry `hirsel_core_job_guest`.
Boot a disposable cgroup v2 initramfs with this image as /init, separate
0755 copies at /source/hirsel and /source/test-worker, its 64 lowercase
SHA-256 digits without a newline in /pin, a nonempty /source/exec.hdata,
the target loader, libc, libm, libpthread and libdl at their Debian multiarch paths and empty
/proc, /dev and /cgroup2 directories. Use root ownership and 0755
directories. Expect `job guest passed` and poweroff. This exercises all
three roles, pin refusal, failure with output, worker loss, both cordon
races, timeout, publisher reply loss, test directories, a request for the
other role and a test job below and above its task limit.

The same image also runs on a cgroup v2 host as PID 1 of a new PID and mount
namespace. Lay the tree out on a private tmpfs, enter it with chroot and start
it in a transient service with the delegation described above.
