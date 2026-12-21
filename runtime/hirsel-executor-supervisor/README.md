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
  Both images receive an empty environment. Only the test worker receives an
  argument beyond argv[0].
* For build service, WORKER is the `libexec/hirsel/build-worker` of the kit
  whose compiler the runner serves. The release binds it to that compiler and
  it refuses a batch pinned to any other.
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
<build|test> <put|get|delete> <32 lowercase hex digits> <decimal count>
```

GET and DELETE require zero bytes. Build PUT and worker output accept 1 through 134,217,728
bytes each. Test PUT accepts 4 through 35,651,588 bytes. The response is a
little-endian u16 HTTP status, u64 remaining custody milliseconds, u64 byte
count and the indicated body. The frontend authenticates and admits requests
before Exec. Use unique IDs across the host's trust domain.

A PUT reserves the ID durably for one attempt and returns 202. An identical
PUT during custody returns 202 with the original deadline. A different body
returns 409. GET returns 202 while busy, 200 after publication (empty for
build, result bytes for test), or 422 with a fixed diagnostic. DELETE returns
204. DELETE and the 1,800,000 ms custody limit drain the worker. A build Depot
commit already underway may finish with admission closed. Other submissions
receive 429 until the slot is free. Never-admitted IDs return 404. Cancelled,
expired and previous-process attempts return 503. Keep the durable ID files
across restarts. Restart fences the old cgroup and removes the old result.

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

The ARM64 VM law additionally links `tests/guest.hirsel` with the above
sources and entry `hirsel_core_executor_guest`. Boot a disposable cgroup v2
initramfs with this image as `/init`, `/source/hirsel` and `/source/test-worker`
(0755, separate copies), its 64 lowercase SHA-256 digits without a newline in
`/pin`, a nonempty `/source/exec.hdata`, a synthetic single byte 42 at the
signing-key path (0400), the target loader and libc at their multiarch paths,
and empty `/proc`, `/dev`, `/scratch` and `/cgroup2` directories. Use root
ownership and mode 0755 for directories. Expect `executor guest passed` and
poweroff. The VM exercises both child roles and the test service as separate
UIDs, including rejection of a writable or incorrectly pinned kit.
