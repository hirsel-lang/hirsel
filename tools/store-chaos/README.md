# Store chaos recovery checks

The native `store-chaos` executable records durable acknowledgements and checks the recovered Store against an independent replay. Each operation reads and updates two of seven hot keys, writes one of 32 additional keys, and replaces one of eight two-chunk blobs. Data, the secondary index and blobs use Tiered residency. On reopen the checker compares all rows, index postings and blob payload hashes with the history, including any recovered operations whose replies were lost. On Linux it drives each fault sequence and checks recovery against dm-log-writes cuts. Build the controller's copy from the repository root.

```sh
HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
mkdir -p target
"$HIRSEL" build tools/store-chaos --frozen --grant Stdin --grant Stdout --grant Stderr --grant Clock --dir . --no-debug-bundle -o target/store-chaos
"$HIRSEL" test tools/store-chaos --frozen --all --grant Fs --grant Stdout -j 2
"$HIRSEL" test tools/store-chaos/stage --frozen --all --grant Fs --grant Stdin --grant Stdout -j 2
```

Keep the host controller separate from cross-compiled guest artifacts. The APFS builder puts a target-native copy beside the fixture. Transfer both executables together.

## Full-stack crash laws

The controller is a standalone package. Use the `stack` stage to run its laws together with the actual guest workload, Store and the S3 simulator. Staging copies the packages into one workspace and adds the Store dependencies only to that copy's tests. Run from the repository root with the shared compiler.

```bash
mkdir -p target
work=$(mktemp -d target/store-stack.XXXXXXXX)
"$HIRSEL" build tools/store-chaos/stage --frozen -o "$work/stage"
"$work/stage" stack "$work" > "$work/grants"
mapfile -t grants < "$work/grants"
"$HIRSEL" lock "$work/src" --offline --package-store core/vendor
(cd "$work/src" && "$HIRSEL" test tools/store-chaos --frozen --all --package-store "$OLDPWD/core/vendor" "${grants[@]}" -j 4)
```

The Directory law cuts simulated power after a durable journal write, a `tend()` installation and an explicit checkpoint. The Bucket law crashes the writer and damages the payload and checksum of populated `objects-cache/tiles.slab` slots on successive reopens. Each reopen must fetch packs from the simulated bucket and pass the same history check. The test owns a local cache directory. The network fixture retains its read-only CA grant.

## Bucket qualification

On Linux x86-64, build the private loopback reset proxy and name the controller and proxy alongside the host tools. For another target use the [reset proxy build instructions](../../runtime/private-faults/README.md#loopback-reset-proxy). Regenerate the policy whenever an executable moves.

```bash
set -e
"$HIRSEL" build compiler/hirsel-runtime-build --frozen -o target/rt-build
f=runtime/private-faults
target/rt-build --runtime-build --emit=obj "$f/rst" "$f/rst/linux.hirsel" >target/rst.o
cc -Wl,-z,noexecstack,--defsym,main=hirsel_core_fault_rst target/rst.o -o target/rst-proxy
chmod 500 target/store-chaos target/rst-proxy
"$HIRSEL" build tools/ci/store_host --frozen --entry local/store_host@1/main/policy --dir . --grant ReadOnlyDir=/usr/bin --grant Stderr -o target/store-policy
target/store-policy "$PWD" "$HOME" "$HIRSEL" minio
grant=$(<target/minio.grant)
"$HIRSEL" build tools/ci/store_host --frozen --entry local/store_host@1/main/minio --grant Tasks --grant Stderr --grant Stdout --grant Random --grant Clock --grant 'Net=Listen 127.0.0.1/32 0-65535;Connect 127.0.0.1/32 1-65535' --grant "Exec=$grant" --dir . -o target/minio
target/minio "--hirsel-exec=$grant" "$PWD" --case relay
target/minio "--hirsel-exec=$grant" "$PWD" --case put_lost_reply
```

The offline relay check exercises a one-shot HTTP refusal, a retry, and a corrupt TLS record. The lost reply check starts disposable MinIO with Docker, OpenSSL and curl with SigV4 support. The host generates a local CA and fresh credentials, binds only to loopback, and removes its container by ID. Omit `--case` for all signed controls, HTTP faults and TCP faults. The controller checks each relay observation. The host aborts multipart uploads, deletes objects and lists both sets again to prove the run prefix is empty.

To include Store histories, build the fixture before generating the policy. The policy names the Hirsel launcher and restricts it to the staged copy named by the digest of `target/bucket`. The launcher supplies the resolver. The fixture reads the public CA from a read-only `certs/CAs` directory and checks it against its network grant. The host keeps `bucket.key` outside that directory and removes it with the other scratch files.

```bash
set -e
mkdir -m 700 target/bucket-ca
openssl req -new -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes -x509 -days 1 -subj /CN=hirsel-chaos-ca -addext basicConstraints=critical,CA:TRUE -keyout target/bucket-ca/ca.key -out target/bucket-ca/ca.crt
work=$(mktemp -d target/bucket-fixture.XXXXXXXX)
"$HIRSEL" run tools/store-chaos/stage --frozen -- bucket "$work" >"$work/args"
mapfile -t args <"$work/args"
"$HIRSEL" lock "$work/src" --offline --package-store core/vendor
"$HIRSEL" build "$work/src/store" --frozen --package-store core/vendor "${args[@]}" -o target/bucket
chmod 500 target/bucket
```

Add `--bucket-fixture` to the MinIO command. Select `--case lincheck` for the two-client conditional write sample. The native controller compares recovered transactions with its synced history. Remove the private `target/bucket-ca` directory when finished.

For clean Tigris controls, explicitly choose the development bucket and provide its credentials in `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`. This samples one endpoint and prefix. It makes no claim across regions. To include Store histories, skip local CA creation, stage with `bucket-tigris` in place of `bucket` to use only system roots and the Tigris endpoint, then name the fixture in the policy and pass `--bucket-fixture` after the bucket name.

```bash
target/store-policy "$PWD" "$HOME" "$HIRSEL" tigris
tg=$(<target/tigris.grant)
"$HIRSEL" build tools/ci/store_host --frozen --entry local/store_host@1/main/tigris --grant Tasks --grant Stderr --grant Stdout --grant Random --grant Clock --grant 'Env=AWS_ACCESS_KEY_ID,AWS_SECRET_ACCESS_KEY' --grant "Exec=$tg" --dir . -o target/tigris
target/tigris "--hirsel-exec=$tg" "$BUCKET"
```

## Live S3 suite

The `remote` entry runs the Store against a real S3 endpoint. Its four scenarios cover the full Store lifecycle, racing owners, `SIGKILL` recovery with followers, and latency. The Store runs only in `fixture` child processes, which share nothing but a random `store-e2e-<hex>/` prefix. The host checks every image they print against its own replay of the acknowledgements. It sweeps the prefix after a pass or a failure and requires a second sweep to find no object or multipart upload.

Copy the settings into `target/remote/run/store.env` with mode 600: `HIRSEL_S3_TEST_ENDPOINT`, `HIRSEL_S3_TEST_REGION`, `HIRSEL_S3_TEST_BUCKET`, `HIRSEL_S3_TEST_ACCESS_KEY` and `HIRSEL_S3_TEST_SECRET_KEY`. Without a bucket name the suite prints `SKIP` and opens no connection. Children receive the first four on standard input and the signing key only through their `Secret` grant. The stage names the `fr-par` endpoint in the fixture's network grant.

```bash
set -e
mkdir -p target/remote
"$HIRSEL" build tools/store-chaos/stage --frozen -o target/remote/stage
work=$(mktemp -d target/remote/work.XXXXXXXX)
target/remote/stage remote "$work" >"$work/args"
mapfile -t args <"$work/args"
"$HIRSEL" lock "$work/src" --offline --package-store core/vendor
run="$PWD/target/remote/run"
mkdir -p -m 700 "$run"
"$HIRSEL" build "$work/src/store" --frozen --package-store core/vendor "${args[@]}" -o "$run/fixture"
printf 'exec_v1.Policy(profiles: [("fixture", Profile(image: "%s/fixture", argv0: "fixture", args: [[Rest]], env: [], dirs: [("work", "%s")]))])\n' "$run" "$run" >"$run/exec.hdata"
"$HIRSEL" build tools/store-chaos --frozen --entry local/store_chaos@1/main/remote --dir "$run" --grant Clock --grant Random --grant Stdout --grant Stderr --grant "Exec=$run/exec.hdata fixture" -o target/remote/remote
target/remote/remote "--hirsel-exec=target/remote/run/exec.hdata fixture"
rm "$run/store.env"
```

Name `lifecycle`, `fencing`, `crash` or `wan` to run one scenario. `FLUSH`, `CUT` and `BLOBS` lines give the value width, bytes and microseconds. `BLOBS` times durable 1 MiB commits of blobs in 64 KiB and 4 KiB chunks, one direct pack a chunk, under a 120 s operation deadline; the other steps use 30 s. `SAMPLE` lines give the count, then the p50, p99 and maximum in microseconds.

## Recovery history

The working directory is the evidence directory. The controller runs `base FILE VERSION` once, then `invoke FILE OP` before issuing each operation and `reply FILE OP` with the fixture output on standard input. Missing acknowledgements record a timeout. The command syncs each event before returning.

Use `branch NEW_FILE SOURCE_FILE` for independent crash images. Both `verify FILE` and `observe FILE` read a fixture dump on standard input and return the checked counts and state digest as JSON. Only `observe` appends a successful open. Its order and the absence of earlier operations bind all later recoveries on that branch.

## Disk fixtures

Build from the checkout root. Use a fresh output directory and regenerate the policy when the compiler or host utilities change.

```bash
set -e
HIRSEL_BIN=$(realpath "$HIRSEL")
mkdir -p target
make -sf runtime/tests/Makefile HIRSEL="$HIRSEL_BIN"
"$HIRSEL_BIN" build tools/ci/store_host --frozen --entry local/store_host@1/main/policy --dir . --grant ReadOnlyDir=/usr/bin --grant Stderr -o target/store-policy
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
"$HIRSEL" build "$work/src/store" --frozen --package-store core/vendor \
  --no-debug-bundle "${args[@]}" -o "$work/fixture"
```

Both hosts launch the fixture with `--hirsel-fault-disk=stdio`, send the 64-byte HFD1 plan on standard input and read receipts from standard error while draining regular fixture replies from standard output. The checker hashes the fixture, checks the handshake and pairs each completion with its issue before reporting it. On APFS, each manifest rename must follow a successful full sync on the same inode. Each host handles requests to fill the disposable volume. It verifies the held inode and mount identity before creating the fill file and releases the hold only after the fill succeeds. Direct's private disk runtime uses synchronous I/O and refuses ring-only plans.

## APFS publication and crash recovery

On macOS, build and run the three APFS host entries from the repository root. `apfs_policy` writes the codesign policy. `apfs_prepare` signs the fixture and names it in the run policy. `apfs_host` manages the disposable images. Each Exec grant must be launched with the same string it was built with.

```sh
mode=qualification shard=0 evidence="target/store-apfs-evidence-1-$shard"
mkdir -p target "$evidence"
work=$(mktemp -d target/apfs-work.XXXXXX)
base=$(cd "$work" && pwd -P)
install -m 700 FIXTURE "$work/fixture"
flags=(--frozen --no-debug-bundle)
"$HIRSEL" build tools/store-chaos --entry local/store_chaos@1/main/apfs_policy "${flags[@]}" --dir "$work" --grant Stderr -o target/apfs-policy
target/apfs-policy "$base"
sign="$work/sign.hdata system"
"$HIRSEL" build tools/store-chaos --entry local/store_chaos@1/main/apfs_prepare "${flags[@]}" --dir "$work" --grant "Exec=$sign" --grant Tasks --grant Stderr -o target/apfs-prepare
target/apfs-prepare "--hirsel-exec=$sign" "$base"
chmod 500 "$work/fixture"
grant="$work/apfs.hdata system,fixture"
"$HIRSEL" build tools/store-chaos --entry local/store_chaos@1/main/apfs_host "${flags[@]}" --dir "$work" --dir "$evidence" --grant Clock --grant "Exec=$grant" --grant Tasks --grant Random --grant Stdout --grant Stderr -o target/apfs-host
target/apfs-host "--hirsel-exec=$grant" "$base" "$mode" "$shard"
```

The image logic runs behind a shell seam, so `"$HIRSEL" test tools/store-chaos --filter apfs` checks the hdiutil and diskutil handling on any host. Each cycle covers ten cases. The original mirrored publications, four rename cuts and ENOSPC case run alongside four overwrite cases. The host stops the writer at a held pack write, cuts inside `tend()` before the first and after the second manifest rename, and stops the writer after a completed checkpoint. The overwrite replaces both a Tiered row and a blob attachment. Publication evidence must show a successful pack sync before manifest sync for the new maintenance cuts. Each case checks the remounted manifests before reopening the Store and replaying its acknowledged transactions.

Use `qualification` for one cycle on shard 0 or `deep` for three shards of at least 180 minutes each. Collect each output as `store-apfs-evidence-ATTEMPT-SHARD` in a fresh directory. From that directory, run the local platform's `store-chaos apfs-aggregate MODE ATTEMPT` to validate all rows and print the summary.

## Linux replay

Use a disposable Linux guest with private mounts and loop devices. Transfer the fixture and `controller` sources from the disk build. In that directory, use the guest's native compiler to name its utilities and fixture in a policy and build the worker. On a matching Linux architecture the staged `verifier/hirsel` can serve as the compiler.

```bash
set -e
chmod 500 fixture
"$HIRSEL" build controller --frozen --entry local/store_chaos@1/main/guest_policy --dir . --grant Stderr -o guest-policy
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
"$HIRSEL" build tools/store-chaos --frozen --entry local/store_chaos@1/main/linux_policy --dir . --grant Stderr -o target/linux-policy
(cd "$evidence" && ../linux-policy "$PWD" "$WORKER" "$VERIFIER")
grant="$evidence/linux.hdata worker,verifier"
"$HIRSEL" build tools/store-chaos --frozen --entry local/store_chaos@1/main/linux_host --dir "$evidence" --grant Clock --grant "Exec=$grant" --grant Tasks --grant Stdout --grant Stderr -o "$evidence/linux-host"
"$evidence/linux-host" "--hirsel-exec=$grant" "${HIRSEL_CHAOS_FILESYSTEMS:-*}" "${HIRSEL_CHAOS_FAULTS:-*}" "${WORKER_ARGS[@]}"
```

The host verifies each preserved copy with Store's offline `scrub_directory` before requesting a live dump. It saves the verification output beside the image and the worker diagnostics in `guest.stderr`. The native controller runs every combination of `HIRSEL_CHAOS_FILESYSTEMS` and `HIRSEL_CHAOS_FAULTS`, each a space-separated selection. Omit both for the full matrix. It appends each result to `linux.ndjson` and exits 1 on failure, 2 for incomplete coverage and 0 only when every cell passes. [`hirsel-store-chaos.timer`](../../deploy/store-chaos/hirsel-store-chaos.timer) runs the full matrix each week on a dedicated chaos host.

The guest generates the io_uring probe for the fixture. It launches bpftrace and saves the kernel events in `ring.log`. For space faults, the guest matches that log or the `syscalls` trace against the held operation and disk completions. A ring witness requires a positive write followed by ENOSPC on the same journal. The exhausted journal may be a successor of the held segment.

For delayed allocation, the guest creates a torn journal from the last acknowledged frame and the interrupted frame. The checker exercises that seed and a checkpoint with split manifest generations. It records the first successful open before requesting the reply marker. Cuts during recovery inherit the original history. Later cuts must preserve the observed prefix and any acknowledged continuation. The checker inspects the cold manifest slots and successor journal before asking the guest to reopen the Store.

After closing the log device, run `cuts checkpoint` or `cuts recovery` in the directory containing the frozen `writes` file. For each cut, copy the clean base image to `replay`, then run `replay WINDOW INDEX` using the same window and zero-based cut index. Mount the reconstructed image only after the command succeeds. Keep the log unchanged until all images have been reconstructed.
