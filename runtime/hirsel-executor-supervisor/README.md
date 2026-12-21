# Linux executor supervisor

Install the native kit's `libexec/hirsel/executor-supervisor` as the image for
Exec profile `supervisor`, cwd `state`, no arguments or environment entries.
Use an absolute image path and pin it. Make the installed image executable by
the frontend. Each invocation exchanges one request with the independently
running supervisor through `state/executor.sock`. Exec can then reap the
request process without affecting the attempt.

Run one supervisor service per dedicated build or test host. Start it in the
same state directory with this argument order.

```text
executor-supervisor serve build FRONT_UID WORKER_UID PUBLISHER_UID WORKER WORKER_SHA256 PUBLISHER PUBLISHER_SHA256
executor-supervisor serve r1build FRONT_UID WORKER_UID PUBLISHER_UID WORKER WORKER_SHA256 PUBLISHER PUBLISHER_SHA256 [TOOLCHAIN_DIR]
executor-supervisor serve test FRONT_UID WORKER_UID PUBLISHER_UID KIT TEST_WORKER_SHA256 PUBLISHER PUBLISHER_SHA256 HIRSEL_SHA256
```

* Use three distinct positive decimal UIDs with matching primary GIDs.
  Run the supervisor as root
  with effective group FRONT_UID. Provision `state` as root:FRONT_UID 0750.
  It is reserved for the supervisor. Only the frontend UID may submit packets.
* Use a dedicated cgroup v2 service with `Delegate=cpu memory pids` and
  `DelegateSubgroup=hirsel-launcher`. The service needs mount, namespace,
  chroot and identity changes. The worker runs without supplementary groups
  or privilege escalation in private PID, IPC, network and mount namespaces.
  Its root is a 1 GiB executable tmpfs with 65,536 inodes and read-only mounts
  of the glibc interpreter and libc from the native Debian multiarch paths.
  Both child roles have a 2 GiB memory limit, no swap, two CPUs of quota,
  128 tasks, 512 open files, a 1 GiB file limit and no core dumps.
* Supply absolute paths to root-owned, single-link, mode 0755 native images
  and their lowercase SHA-256 digests. The worker reads the request on stdin
  and writes its binary result on stdout. It must exit zero for publication.
  Both images receive an empty environment. The publisher receives only
  its program name.
* For build service, WORKER is the `libexec/hirsel/build-worker` of the kit
  whose compiler the runner serves. The release binds it to that compiler and
  it refuses a batch pinned to any other.
* For `r1build`, supply TOOLCHAIN_DIR when the worker is built with
  `LaunchReadOnlyDir=toolchain`. Use an absolute, root-owned directory on a
  read-only mount with group and other write permissions disabled. Provision
  only the worker-readable standard library, shell, Tasks shell and descriptor
  matching the worker's embedded SHA-256 pins. The worker verifies the files.
  The supervisor checks the directory at startup and again before mounting
  it inside the worker at `/toolchain` with `ro,nosuid,nodev,noexec`. It passes
  `["worker", "--hirsel-dir=toolchain", "/toolchain", "--"]`. Direct requires
  the final `--` to end the launch options. Omitting the directory gives a
  fixture worker `["worker"]` and no mount. The test kit and its executable
  pins are separate.
* For test service, KIT names an absolute, root-managed, read-only mount of
  the operator-verified native kit. Include `test-worker`, `hirsel`, the full
  matching toolchain and Exec helper, and `exec.hdata`. Make them accessible
  to WORKER_UID. Keep the top level and both images root-owned. The compiler
  expects its private `toolchain/` subtree to be owned by WORKER_UID with
  installed modes preserved. Provision it offline and expose it only through
  the read-only mount. Build the worker with its compiler mounted at `/kit`
  so the pinned absolute helper path also resolves in the child.
  The supervisor checks both executable pins at startup and
  again on the isolated mount. Direct checks the helper and policy pins.
  The test worker runs in `/` with one argument
  `--hirsel-exec=kit/exec.hdata hirsel`. Build from a directory containing
  `kit/exec.hdata` with `Exec=kit/exec.hdata hirsel`. The policy file is relative
  to the build directory and to the worker root at launch. Configure it for
  `/kit/hirsel`, cwd key `work` bound to `/work`. Each attempt gets a
  read-only `/kit`, a fresh writable `/work`, private procfs and `/dev/null`.
  No credentials belong in the kit.
* Provision `/etc/hirsel-runner/executor-signing-key` as a regular single-link
  file owned by PUBLISHER_UID with mode 0400 in a root-managed, traversable
  directory. Use Direct Secret source `file:/etc/hirsel-runner/executor-signing-key`
  with policy `sign(ed25519)`. The supervisor checks metadata at startup and
  before publication. The worker cannot see this path.
* The trusted publisher reads two little-endian u64 lengths on stdin, then the
  original request and the worker result in that order. Validate the pair
  against the installed compiler and role before signing. Exit zero only after
  the required Depot writes have committed. The publisher receives no client
  socket. Its stdout and both children's stderr go to /dev/null.

The Exec request is one ASCII line followed by exactly the declared raw bytes
and EOF. Use one space between fields and LF after the count.

```text
<build|test|r1build> <offer|probe|check|put|get|delete> <32 lowercase hex digits> <decimal count>
```

CHECK, GET and DELETE require zero bytes. OFFER and PROBE take the 32-byte scoped
action key. Build PUT and worker output accept 1 through 134,217,728
bytes each. Test PUT accepts 4 through 35,651,588 bytes. The response is a
little-endian u16 HTTP status, u64 remaining custody milliseconds, u64 byte
count and the indicated body. The frontend authenticates and admits requests
before Exec. Use unique IDs across the host's trust domain.

OFFER reports availability without reserving anything. PROBE reserves the
ID durably and returns 204 with up to 60 seconds to upload. A matching build
already in custody returns 202 and attaches the new waiter without upload.
Tests never share executions. The frontend derives the ID from the authenticated
principal, scoped action, random caller capability and attempt ID. CHECK
requires live custody before the frontend reads the upload. A restart loses
all grants and retains consumed IDs. Only the supervisor generation holding
the reservation may start the worker.

PUT verifies ownership again and starts one attempt with status 202. An identical
PUT during custody returns 202 with the original deadline. A different body
returns 409. GET returns 202 while busy, 200 after publication (empty for
build, result bytes for test), or 422 with a fixed diagnostic. DELETE returns
204. DELETE and the 1,800,000 ms custody limit drain the worker. A build Depot
commit already underway may finish with admission closed. Other submissions
receive 429 until the slot is free. Never-admitted IDs return 404. Cancelled,
expired and previous-process attempts return 503. Keep the durable ID files
across restarts. Restart fences the old cgroup and removes the old result.

## Selecting a worker

A trusted client kit can specify one numeric socket address in `build.addr`
or `test.addr`, or list one worker per line in the corresponding file.

```text
ADDRESS QUEUE_MS BYTES_PER_MS EXECUTION_MS RETURN_MS MAX_INPUT_BYTES POLICY
```

All workers use the same authorized port, TLS name, roots, bearer and signer.
Supply measured bandwidth and predicted times. Reserve a worker for small
jobs by setting a lower input ceiling. Policies are `ready`, `warm`, `leased`
(excluded), or `isolated-approved=ACTION_SHA256`. Use the last form only
after authorizing that exact scoped action for isolated execution, including
capacity, cost and source access. Excluded workers receive no requests.

For explicit remote execution the client asks eligible workers for GET
`/offer` with the role, compiler, target, builder, input size, output limit,
action digest and caller capability. Existing operations take priority.
Otherwise the client minimizes queue time plus missing bytes divided by
bandwidth plus execution and return time, preferring warmth on ties.
A refused reservation may yield to another offer before upload. After a
lost reply the client queries the original worker and ID. It never resends
the job. GET binds the delivered result to that caller, attempt and action.
DELETE detaches the caller, cancelling work only when the last waiter leaves.

## Complete executable protocol

Run the frontend and supervisor with role `r1build` and the optional
supervisor directory above. Use a worker that implements `HIRSNAP` v1 and the
`local/hirsel_depot_publisher@0/main/release` publisher. Each frontend serves
one authenticated source audience. Configure `release.origin` as the exact
HTTPS Depot origin and `release.policy` and `release.audience` as lowercase
hexadecimal SHA-256 values. The client and publisher derive that origin
from the Depot endpoint and use the same policy and audience files.
The publisher checks its installed compiler and role. Its signing key must
correspond to the configured builder public key. It signs cache records only.

Use `client.release_attempt` on the approved HTTPS build session. Every
request under `/v1/release-attempts/<32 lowercase hex digits>` carries
`attempts.release_claims` (compiler, target, builder, limit, policy, audience
and Depot origin) and the executor bearer credential.

1. Send the hex manifest as `Hirsel-Manifest` with the scoped action and
   size headers. GET `/admission` checks the claims and asks the supervisor
   for custody. A 202 attaches to a matching operation. A 204 grants a
   reservation with `Hirsel-Custody-Remaining-Ms` and `Hirsel-Blobs`.
   Bit 0 requests options and bit 1 requests the capture.
2. PUT the attempt with `application/vnd.hirsel.snapshot.v1`, decimal `Hirsel-Blobs`
   mask, manifest and requested bytes in bit order. The frontend retains
   only the last accepted snapshot in memory. An omitted object that has
   since been evicted returns 409. The frontend verifies sizes and digests
   before handing the complete snapshot to the supervisor.
3. Use the existing 202 custody, GET status and DELETE cancellation contract
   with the `r1build` prefix. Up to 32 simultaneous waiter IDs may share one
   byte-identical sealed request and its original deadline. Only the last
   DELETE cancels the job. A successful GET has an empty body. Read the
   signed executable using `fleet.lookup_release` at the Depot.

All lengths are little-endian u64. Hashes are raw SHA-256. The 192-byte
`fleet.snapshot_manifest` contains `HIRSNAP\x01`, compiler, audience, policy,
output bound, then size and hash pairs for options and capture. The complete
snapshot includes both blobs and fits in 32 MiB and the configured bound.
`fleet.release_options` encodes the effective entry, grants, root limit,
logical member, page size and ordered action flags in at most 1 MiB.
The second blob is the logical capture. Never open a client path.
`fleet.check_snapshot` returns the capture offset. Decode options between
byte 192 and that offset, validate the capture with the installed compiler
and recompute the release query against the installed tools and standard
library. The worker has no signing credentials.

`fleet.release_result` emits `HIRDONE\x01`, the full snapshot hash, checked
plan digest, standard library hash, three sizes and the executable, optional
dependency page and optional link page. The full result fits the requested
bound (at most 128 MiB). The supervisor seals both files and prefixes the
ordinary two-length publication with `HIRPUB\x01\x01`. The publisher recomputes
the action from the snapshot and checked result. It writes the private pages
and their `HIRPAGE` v1 index, then the executable, then the signed 120-byte
`HIRREL` v1 manifest. The manifest catalog is the commit point.

For checkpoints use Depot entry `main_private` or `s3_private`. Provision
the additional source bearer only to principals entitled to the inputs,
with MAC authority on the server and TLS send authority on the publisher
and authorized readers. It must differ from the executable-cache bearer.
`fleet.private_session` sends this credential and `Hirsel-Source-Audience`.
The Depot authenticates both on each catalog and pack request, including
ranges, and stores private objects under an audience-specific prefix.
Use `fleet.private_record` with `page_index` and `read_page`, checking current
source entitlement at each read.

## Native laws

Use the runtime compiler from the kit build. Run the tests from an empty
directory. The fixture emulates the two separately installed compiler images.
Pass a fresh empty delegated cgroup directory as the sole argument for the
additional kernel teardown law. Under ARM64 user emulation pass
`--fixture /absolute/path/to/native-laws` to exec the host-native fixture.

```sh
"$RT_BUILD" --runtime-build --emit=obj --target=linux-x86_64 \
    runtime/hirsel-serving-linux/*.hirsel runtime/hirsel-rt-host/native/linux_amd64.hirsel \
    runtime/hirsel-rt-tls/bare/sha256.hirsel runtime/hirsel-executor-supervisor/*.hirsel \
    runtime/hirsel-executor-supervisor/tests/laws.hirsel >"$out/laws.o"
cc -pie -Wl,-z,noexecstack,--defsym,main=hirsel_core_executor_tests "$out/laws.o" -o "$out/laws"
mkdir "$out/state"
(cd "$out/state" && ../laws)
```

To check the toolchain directory rules with Bubblewrap, map the caller
to UID 0 inside a private user namespace. The two read-only test mounts
differ in group write permission. The writable root and the foreign-owned
`/usr` mount must also be refused.

```sh
mkdir "$out/source" "$out/unsafe"
chmod 755 "$out/source"
chmod 775 "$out/unsafe"
bwrap --unshare-user --uid 0 --gid 0 --ro-bind /usr /usr \
    --symlink usr/lib /lib --symlink usr/lib64 /lib64 --ro-bind "$out/laws" /laws \
    --ro-bind "$out/source" /source --ro-bind "$out/unsafe" /unsafe \
    --dir /writable --chdir / /laws --roots /source /writable /unsafe /usr
```

The ARM64 VM law additionally links `tests/guest.hirsel` with the above
sources and entry `hirsel_core_executor_guest`. Boot a disposable cgroup v2
initramfs with this image as `/init`, `/source/hirsel` and `/source/test-worker`
(0755, separate copies), its 64 lowercase SHA-256 digits without a newline in
`/pin`, a nonempty `/source/exec.hdata`, a synthetic single byte 42 at the
signing-key path (0400), the target loader and libc at their multiarch paths,
and empty `/proc`, `/dev`, `/scratch` and `/cgroup2` directories. Use root
ownership and mode 0755 for directories. Expect `executor guest passed` and
poweroff. The VM exercises both child roles and the test service as separate
UIDs, including rejection of a writable or incorrectly pinned kit. The
`r1build` fixture uses the same source mount to check the launcher arguments,
read a file under `/toolchain`, verify the mount flags and reject a write.

## Shared hosts

With a mounted toolchain or kit, the final optional argument to `serve`
names an existing regular lease file. The supervisor takes a nonblocking
shared lock before an idle offer or reservation. Exclusive occupation
refuses admission with 429. Custody holds the shared lock through execution,
publication and drain. Give each role its own supervisor state directory,
publisher identity and signing mount. The pooled frontend uses the
`state` directory for release jobs and `tests` for test jobs. Both
supervisors on one machine must use the same lease file.
