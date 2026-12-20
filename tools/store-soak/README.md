# Linux Store soak

Build the monitor and seeded leak control from the repository root. Set `BIN` and `RUN_PARENT` to absolute directories. The monitor resolves receipt directories and envelope files relative to its working directory. The supervisor reads procfs, creates child cgroups inside its delegated service and pins the launcher and Linux utilities in an Exec policy. Use canonical paths and regenerate the policy when the paths or executables change.

```sh
HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
mkdir -p "$BIN" "$RUN_PARENT"
"$HIRSEL" test tools/store-soak --frozen --all --backend direct --grant Fs -j 2
"$HIRSEL" build tools/store-soak --frozen --backend direct --no-debug-bundle \
  --entry local/store_soak@1/main/soak --grant Stdout --grant Stderr --dir . -o "$BIN/soak"
"$HIRSEL" build tools/store-soak --frozen --backend direct --no-debug-bundle \
  --entry local/store_soak@1/main/seed --grant Clock --dir . \
  --grant ReadOnlyDir=/proc/self --grant Stderr -o "$BIN/soak-positive"
(cd "$RUN_PARENT" && "$BIN/soak-positive")
```

The last command creates a fresh `positive/` directory and must exit 1 with the private-memory slope diagnostic. Verify the six samples and rejection with the monitor. The supervisor repeats this check before starting a run.

Use Bash to stage the checkout's Store and the Place in a fresh workspace. Build the workload with a Store-capable LLVM driver, the checkout's glibc runtime and its C linker driver. Set `BUNDLE` to an installed Hirsel distribution containing the launcher and Store helpers.

```sh
(cd "$RUN_PARENT" && "$BIN/soak" proof positive)
set -e
mkdir -p target
work=$(mktemp -d target/soak-place.XXXXXXXX)
"$HIRSEL" run tools/store-chaos/stage --frozen -- soak "$work" >"$work/args"
mapfile -t args <"$work/args"
"$HIRSEL" lock "$work/src" --offline --package-store core/vendor
"$DRIVER" build "$work/src/store" --frozen --package-store core/vendor --backend llvm \
  --runtime "$RUNTIME" --cc "$CC" "${args[@]}" -o "$work/soak-place"
mv "$work/soak-place" "$BIN/soak-place"
```

Mount a private 128 MiB tmpfs for Place B and leave Place A and the evidence on a different device. Use a fresh run path. Run under a user systemd service with a delegated memory controller so each Place has its own cgroup with a 2 GiB limit and no swap.

```sh
mkdir -p "$PRESSURE"
sudo mount -t tmpfs -o size=128m,mode=0700,uid="$(id -u)",gid="$(id -g)",nosuid,nodev,noexec soak-pressure "$PRESSURE"
"$HIRSEL" build tools/store-soak --frozen --backend direct --no-debug-bundle \
  --entry local/store_soak@1/main/policy --grant ReadOnlyDir=/usr/bin \
  --grant "ReadOnlyDir=$BUNDLE" --dir target --grant Stderr -o target/soak-policy
target/soak-policy "$RUN_PARENT" "$PRESSURE" "$BUNDLE"
grant=$(cat target/soak.grant)
"$HIRSEL" build tools/store-soak --frozen --backend direct --no-debug-bundle \
  --entry local/store_soak@1/main/supervise --dir "$RUN_PARENT" --dir "$PRESSURE" \
  --grant ReadOnlyDir=/proc --grant ReadOnlyDir=/proc/self --dir /sys/fs/cgroup \
  --grant Tasks --grant Clock --grant Stdout --grant Stderr --grant "Exec=$grant" -o target/supervise
systemd-run --user --unit=hirsel-store-soak-dry --wait --pipe --collect \
  -p Delegate=yes --working-directory="$PWD" \
  "$PWD/target/supervise" "--hirsel-exec=$grant" "$RUN_PARENT" "$PRESSURE" \
  "$BUNDLE" "$BIN/soak-place" dry "$(git rev-parse HEAD)" dry
(cd "$RUN_PARENT" && "$BIN/soak" check dry/receipts)
```

The dry run takes about two minutes after warm-up. It runs a crash with one unacknowledged operation in flight and natural ENOSPC during a checkpoint. The final arguments are the fresh run directory name, driver revision and mode. Append two integers after `dry` to set the sample interval and crash offset in seconds. Preserve each fault copy and both external acknowledgement ledgers under the run's `evidence/` directory. Use a fresh mount or empty Place B directory for the next run.

Use `control` with a new run directory and remove `--wait --pipe` to run 24 hours independently of SSH. The detached unit emits its logs through `journalctl --user -u UNIT`.

On the receiving host, build the native sync client from the checkout root. The Exec policy pins the host's rsync and restricts the transfer to JSON receipts under the run parent. Rebuild when that directory or the rsync image changes.

```sh
mkdir -p target "$RUN_PARENT"
image=$(realpath "$(command -v rsync)")
digest=$(sha256sum "$image" | cut -d' ' -f1)
cat > target/soak-rsync.hdata <<EOF
exec_v1.Policy(profiles: [
    ("rsync", Profile(image: "$image", sha256: "$digest", argv0: "rsync",
        args: [[Lit("--recursive"), Lit("--times"), Lit("--include=*.json"), Lit("--exclude=*"),
                Lit("-e"), Lit("ssh -o BatchMode=yes -o ConnectTimeout=10"), Lit("--"), Any, Lit(".")]],
        env: [("SSH_AUTH_SOCK", Caller)], dirs: [("receipts", "$RUN_PARENT")])),
])
EOF
"$HIRSEL" build tools/store-soak --frozen --backend direct --no-debug-bundle \
  --entry local/store_soak@1/main/sync_receipts --grant Clock --grant Stderr \
  --grant Env=SSH_AUTH_SOCK --dir "$RUN_PARENT" --grant "Exec=target/soak-rsync.hdata rsync" -o target/soak-sync
target/soak-sync "--hirsel-exec=target/soak-rsync.hdata rsync" USER@HOST:/absolute/run/receipts control/receipts
```

The client pulls every 30 seconds, checks the receipt chain after each successful transfer and stops on a verified `complete` or `failed` receipt. A broken chain or a transfer that fails or exceeds 45 seconds stops the client with an error. Run `"$BIN/soak" check --live control/receipts` from the run parent to evaluate the current prefix.

After 24 hours, run `"$BIN/soak" freeze control/receipts envelopes.json` from the run parent. Use `measured envelopes.json` to start a 72-hour run with the same executable, host and workload. Compare complete measured receipts with `"$BIN/soak" evaluate measured/receipts envelopes.json` from the run parent. Each full day includes two-hourly Place B crashes, isolated pressure at hour 12 and a sample every hour.

The corresponding Store contents are checked against a separately maintained model, including the commit chain, bounded logical rows, SHA-256 of observed blob bytes, and trimmed events. At each quiescent point the sampler uses Linux anonymous PSS and private clean, dirty and huge-page RSS from `smaps_rollup`. It records the full PSS and RSS alongside them. Allocated Store bytes exclude preserved copies. The limit on Store resident charge is 768 MiB. The declared absolute runtime ceilings are 2 GiB private PSS and RSS, 4,096 VMAs, 128× allocated-to-logical Store bytes and 1,000 ms rolling p99. Frozen noisy limits come from hours 3 through 24. The memory slope ceiling is 1 MiB/h. Exact checks run at each post-drain sample.

Both Stores use the Directory backend with a Memory-resident log. Place A also exercises the Store branch follower on a temporary fork each cycle; Place B takes the crash and pressure checks of Directory recovery. The Bucket host-stream janitor needs a separate workload with an attached Bucket authority and stream slot.
