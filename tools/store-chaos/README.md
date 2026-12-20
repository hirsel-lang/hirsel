# Store chaos recovery checks

The native `store-chaos` executable records the two-key workload and checks its recovered state. On Linux it drives each fault sequence and checks recovery against dm-log-writes cuts. Build the controller's copy from the repository root.

```sh
HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
mkdir -p target
"$HIRSEL" build tools/store-chaos --frozen --grant Stdin --grant Stdout --grant Stderr --grant Clock --dir . --backend direct --no-debug-bundle -o target/store-chaos
"$HIRSEL" test tools/store-chaos --frozen --backend direct --all --grant Fs --grant Stdout -j 2
"$HIRSEL" test tools/store-chaos/stage --frozen --backend direct --all --grant Fs --grant Stdin --grant Stdout -j 2
python3 -B tools/store-chaos/test_harness.py
```

The relay test needs Go on `PATH` or the prebuilt test identity helper in `HIRSEL_TEST_IDENTITY`. Signed Bucket controls without a fixture use `target/store-chaos` by default. Set `HIRSEL_CHAOS_TOOL` to an absolute path for another host build. When cross-compiling the guest, keep the controller's host build separate. The APFS and Bucket fixture builders put a target-native copy beside the fixture. Transfer both executables together.

## Bucket qualification

After building the controller, run the disposable MinIO host with Docker, OpenSSL, curl and boto3. It generates a local CA and fresh credentials, binds only to loopback, and removes its container by ID. The relay checks that both the run prefix and multipart upload list are empty after cleanup.

```bash
set -e
"$HIRSEL" build tools/ci/store_host --frozen --entry local/store_host@1/main/policy --grant ReadOnlyDir=/usr/bin --grant "ReadOnlyDir=$(dirname "$HIRSEL")" --dir . --grant Stderr -o target/store-policy
target/store-policy "$PWD" "$HOME" "$HIRSEL" minio
grant=$(<target/minio.grant)
"$HIRSEL" build tools/ci/store_host --frozen --entry local/store_host@1/main/minio --grant Tasks --grant Stderr --grant Stdout --grant Random --grant "Exec=$grant" --dir . -o target/minio
target/minio "--hirsel-exec=$grant" "$PWD" --case put_lost_reply
```

Omit `--case put_lost_reply` for the whole suite. To use a different launcher, pass its absolute path as the third argument to `target/store-policy`.

Stage the signed fixture and the two-client provider check in one private Store workspace. Use a Store driver supporting the environment-backed KDF Secret grant. For a cross-build pass the same `--target` to both builds and supply the matching `--runtime` and `--cc` to the fixture build.

```bash
set -e
mkdir -p target "$BIN"
work=$(mktemp -d target/bucket-fixture.XXXXXXXX)
"$HIRSEL" run tools/store-chaos/stage --frozen -- bucket "$work" >"$work/args"
mapfile -t args <"$work/args"
"$HIRSEL" lock "$work/src" --offline --package-store core/vendor
"$DRIVER" build "$work/src/store" --frozen --package-store core/vendor "${args[@]}" -o "$work/bucket"
"$HIRSEL" build tools/store-chaos --frozen --grant Stdin --grant Stdout --grant Stderr --grant Clock --dir . --backend direct --no-debug-bundle -o "$work/store-chaos"
mv "$work/bucket" "$work/store-chaos" "$BIN/"
```

To include Store histories, add `--bucket-fixture PATH` to the MinIO command. Keep the matching controller beside the fixture. Select `--case lincheck` for the two-client conditional write sample. With credentials for the development bucket, `python3 -B tools/store-chaos/relay.py --tigris --bucket-fixture PATH --case lincheck` samples one endpoint and prefix. It makes no claim across regions. Tigris runs only clean controls.

The native controller selects the operations, checks each relay observation and compares recovered transactions with its synced history. The host runs the independent signed client, handles the loopback HTTP and TCP relay, and starts the fixture through `hirsel launcher run`.

## Recovery history

The working directory is the evidence directory. The controller runs `base FILE VERSION` once, then `invoke FILE OP` before issuing each operation and `reply FILE OP` with the fixture output on standard input. Missing acknowledgements record a timeout. The command syncs each event before returning.

Use `branch NEW_FILE SOURCE_FILE` for independent crash images. Both `verify FILE` and `observe FILE` read a fixture dump on standard input and return the checked counts and state digest as JSON. Only `observe` appends a successful open. Its order and the absence of earlier operations bind all later recoveries on that branch.

## Disk fixtures

Build from the checkout root. Use a fresh output directory and regenerate the policy when the compiler or host utilities change.

```bash
set -e
HIRSEL_BIN=$(realpath "$HIRSEL")
mkdir -p target
"$HIRSEL_BIN" build tools/ci/store_host --frozen --entry local/store_host@1/main/policy --grant ReadOnlyDir=/usr/bin --grant "ReadOnlyDir=$(dirname "$HIRSEL_BIN")" --dir . --grant Stderr -o target/store-policy
target/store-policy "$PWD" "$HOME" "$HIRSEL_BIN"
grant=$(<target/store-host.grant)
"$HIRSEL_BIN" build tools/ci/store_host --frozen --grant Tasks --grant Stderr --grant "Exec=$grant" --dir . -o target/store-host
target/store-host "--hirsel-exec=$grant" "$PWD" "$HIRSEL_BIN" linux-x86_64 "$OUTPUT"
```

Append the path to a prebuilt private runtime to skip building it. With a prebuilt Darwin runtime use the matching private compiler kit and append the archive path as well. The other targets are `linux-arm64` and `darwin-arm64`. The host builds the private runtime and the native staging tool creates an isolated Store workspace. Darwin staging checks undefined references in every archive member before linking.

For a regular Directory fixture without fault injection, use `mode=disk` in the following Bash commands. Select `retention` for the native retention trace. Run that executable in a fresh directory to record the workload on standard output.

```bash
set -e
mkdir -p target
mode=retention
work=$(mktemp -d target/store-fixture.XXXXXXXX)
"$HIRSEL" run tools/store-chaos/stage --frozen -- "$mode" "$work" >"$work/args"
mapfile -t args <"$work/args"
"$HIRSEL" lock "$work/src" --offline --package-store core/vendor
"$HIRSEL" build "$work/src/store" --frozen --package-store core/vendor --backend direct \
  --no-debug-bundle "${args[@]}" -o "$work/fixture"
```

APFS launches `store-chaos disk-peer` in the fixture directory. The checker hashes the fixture, emits the 64-byte HFD1 plan and reads the private fixture socket on standard input. It checks the handshake and pairs each completion with its issue before reporting it. On APFS, each manifest rename must follow a successful full sync on the same inode.

The APFS host passes the socket to the fixture. The Linux guest sends the same plan on standard input and reads receipts from standard error while draining regular fixture replies from standard output. Each host handles requests to fill the disposable volume. It verifies the held inode and mount identity before creating the fill file and releases the hold only after the fill succeeds. Direct's private disk runtime uses synchronous I/O and refuses ring-only plans.

## APFS publication and crash recovery

On macOS, run `python3 tools/store-chaos/recover.py apfs FIXTURE OUTPUT MODE SHARD`. The host signs the fixture and manages disposable images. The native checker drives two mirrored publications, four cuts around the two renames, and an ENOSPC case. Each case checks the remounted manifests before reopening the Store and replaying its acknowledged transactions.

Use `qualification` for one cycle on shard 0 or `deep` for three shards of at least 180 minutes each. Collect each output as `store-apfs-evidence-ATTEMPT-SHARD` in a fresh directory. From that directory, run the local platform's `store-chaos apfs-aggregate MODE ATTEMPT` to validate all rows and print the summary.

## Linux replay

Use a disposable Linux guest with private mounts and loop devices. Transfer the fixture and `controller` sources from the disk build. In that directory, use the guest's native compiler to pin its utilities and fixture and build the worker. On a matching Linux architecture the staged `verifier/hirsel` can serve as the compiler.

```bash
set -e
chmod 500 fixture
"$HIRSEL" build controller --frozen --entry local/store_chaos@1/main/guest_policy --grant ReadOnlyDir=/usr/bin --dir . --grant Stderr -o guest-policy
./guest-policy "$PWD"
grant="guest.hdata system,fixture"
"$HIRSEL" build controller --frozen --entry local/store_chaos@1/main/linux_guest --grant Tasks --grant Random --grant Clock --dir . --grant Stdin --grant Stdout --grant Stderr --grant "Exec=$grant" -o guest
./guest "--hirsel-exec=$grant" "$PWD"
```

The last command runs as root inside the guest. It takes an optional reactor argument (`auto`, `epoll` or `io_uring`).

On the host, set `WORKER` to an absolute executable such as `/usr/bin/ssh`. Supply its arguments in the Bash array `WORKER_ARGS` so it starts the worker in its fixture directory and forwards its standard streams. Use a host-native build of the same disk fixture for `VERIFIER`. Pin both executables in a new evidence directory under the checkout.

```bash
set -e
evidence=$(mktemp -d target/linux-chaos.XXXXXXXX)
WORKER=$(realpath "$WORKER")
VERIFIER=$(realpath "$VERIFIER")
chmod 500 "$VERIFIER"
"$HIRSEL" build tools/store-chaos --frozen --entry local/store_chaos@1/main/linux_policy --grant "ReadOnlyDir=$(dirname "$WORKER")" --grant "ReadOnlyDir=$(dirname "$VERIFIER")" --dir . --grant Stderr -o target/linux-policy
(cd "$evidence" && ../linux-policy "$PWD" "$WORKER" "$VERIFIER")
grant="$evidence/linux.hdata worker,verifier"
"$HIRSEL" build tools/store-chaos --frozen --entry local/store_chaos@1/main/linux_host --dir "$evidence" --grant Clock --grant "Exec=$grant" --grant Tasks --grant Stdout --grant Stderr -o "$evidence/linux-host"
"$evidence/linux-host" "--hirsel-exec=$grant" "${HIRSEL_CHAOS_FILESYSTEMS:-*}" "${HIRSEL_CHAOS_FAULTS:-*}" "${WORKER_ARGS[@]}"
```

The host verifies each preserved copy with Store's offline `scrub_directory` before requesting a live dump. It saves the verification output beside the image and the worker diagnostics in `guest.stderr`. The native controller runs every combination of `HIRSEL_CHAOS_FILESYSTEMS` and `HIRSEL_CHAOS_FAULTS`, each a space-separated selection. Omit both for the full matrix. It appends each result to `linux.ndjson` and exits 1 on failure, 2 for incomplete coverage and 0 only when every cell passes.

The guest generates the io_uring probe for the fixture. It launches bpftrace and saves the kernel events in `ring.log`. For space faults, the guest matches that log or the `syscalls` trace against the held operation and disk completions. A ring witness requires a positive write followed by ENOSPC on the same journal. The exhausted journal may be a successor of the held segment.

For delayed allocation, the guest creates a torn journal from the last acknowledged frame and the interrupted frame. The checker exercises that seed and a checkpoint with split manifest generations. It records the first successful open before requesting the reply marker. Cuts during recovery inherit the original history. Later cuts must preserve the observed prefix and any acknowledged continuation. The checker inspects the cold manifest slots and successor journal before asking the guest to reopen the Store.

After closing the log device, run `cuts checkpoint` or `cuts recovery` in the directory containing the frozen `writes` file. For each cut, copy the clean base image to `replay`, then run `replay WINDOW INDEX` using the same window and zero-based cut index. Mount the reconstructed image only after the command succeeds. Keep the log unchanged until all images have been reconstructed.
