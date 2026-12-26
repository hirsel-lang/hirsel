# Linux Store soak

Build the monitor and seeded leak control from the repository root. Set `BIN` and `RUN_PARENT` to absolute directories. The monitor resolves receipt directories and envelope files relative to its working directory. The supervisor reads procfs, creates child cgroups inside its delegated service and names the launcher and Linux utilities in an Exec policy. Use canonical paths and regenerate the policy when the paths change.

```sh
HIRSEL="$HOME/.cache/hirsel/self-host/hirsel"
mkdir -p "$BIN" "$RUN_PARENT"
"$HIRSEL" test tools/store-soak --frozen --all --grant Fs -j 2
"$HIRSEL" build tools/store-soak --frozen --no-debug-bundle \
  --entry local/store_soak@1/main/soak --grant Stdout --grant Stderr --dir . -o "$BIN/soak"
"$HIRSEL" build tools/store-soak --frozen --no-debug-bundle \
  --entry local/store_soak@1/main/seed --grant Clock --dir . \
  --grant ReadOnlyDir=/proc/self --grant Stderr -o "$BIN/soak-positive"
(cd "$RUN_PARENT" && "$BIN/soak-positive")
```

The last command creates a fresh `positive/` directory and must exit 1 with the private-memory slope diagnostic. It exits 2 when the control cannot run or the evaluator accepts the leak. Verify the six samples and rejection with the monitor. The supervisor repeats this check before starting a run.

Use Bash to stage the checkout's Store and the Place in a fresh workspace. Set `BUNDLE` to a kit with the launcher and the Store tool. `tools/compiler-cycle kit "$BUNDLE" store_tool` builds one from the checkout.

```sh
(cd "$RUN_PARENT" && "$BIN/soak" proof positive)
set -e
mkdir -p target
work=$(mktemp -d target/soak-place.XXXXXXXX)
"$HIRSEL" run tools/store-chaos/stage --frozen -- soak "$work" >"$work/args"
mapfile -t args <"$work/args"
"$HIRSEL" lock "$work/src" --offline --package-store core/vendor
"$HIRSEL" build "$work/src/store" --frozen --package-store core/vendor \
  "${args[@]}" -o "$work/soak-place"
mv "$work/soak-place" "$BIN/soak-place"
```

Mount a private 128 MiB tmpfs for Place B and leave Place A and the evidence on a different device. Use a fresh run path. Run under a user systemd service with a delegated memory controller so each Place has its own cgroup with a 2 GiB limit and no swap.

```sh
mkdir -p "$PRESSURE"
sudo mount -t tmpfs -o size=128m,mode=0700,uid="$(id -u)",gid="$(id -g)",nosuid,nodev,noexec soak-pressure "$PRESSURE"
"$HIRSEL" build tools/store-soak --frozen --no-debug-bundle \
  --entry local/store_soak@1/main/policy --dir target --grant Stderr -o target/soak-policy
target/soak-policy "$RUN_PARENT" "$PRESSURE" "$BUNDLE"  # append /usr/bin/gnu where uutils owns /usr/bin/stat
grant=$(cat target/soak.grant)
"$HIRSEL" build tools/store-soak --frozen --no-debug-bundle \
  --entry local/store_soak@1/main/supervise --dir "$RUN_PARENT" --dir "$PRESSURE" \
  --grant ReadOnlyDir=/proc --grant ReadOnlyDir=/proc/self --dir /sys/fs/cgroup \
  --grant Tasks --grant Clock --grant Stdout --grant Stderr --grant "Exec=$grant" -o target/supervise
systemd-run --user --unit=hirsel-store-soak-dry --wait --pipe --collect \
  -p Delegate=yes --working-directory="$PWD" \
  "$PWD/target/supervise" "--hirsel-exec=$grant" "$RUN_PARENT" "$PRESSURE" \
  "$BUNDLE" "$BIN/soak-place" dry "$(git rev-parse HEAD)" dry
(cd "$RUN_PARENT" && "$BIN/soak" check dry/receipts)
```

The dry run takes about a minute after warm-up. It kills Place B with one unacknowledged operation in flight and fills its volume until a checkpoint gets ENOSPC. The final arguments are the fresh run directory name, driver revision and mode. Append two integers after `dry` to set the sample interval and crash offset in seconds. Preserve each fault copy and both external acknowledgement ledgers under the run's `evidence/` directory. Use a fresh mount or empty Place B directory for the next run.

Use `control` with a new run directory and remove `--wait --pipe` to run 24 hours independently of SSH. The detached unit emits its logs through `journalctl --user -u UNIT`. [`hirsel-store-soak@.service`](../../deploy/store-soak/hirsel-store-soak@.service) is an installed form of that run.

On the receiving host, build the native sync client from the checkout root. The Exec policy names the host's rsync and restricts the transfer to JSON receipts under the run parent. Rebuild when that directory or the rsync path changes.

```sh
mkdir -p target "$RUN_PARENT"
image=$(realpath "$(command -v rsync)")
cat > target/soak-rsync.hdata <<EOF
exec_v1.Policy(profiles: [
    ("rsync", Profile(image: "$image", argv0: "rsync",
        args: [[Lit("--recursive"), Lit("--times"), Lit("--include=*.json"), Lit("--exclude=*"),
                Lit("-e"), Lit("ssh -o BatchMode=yes -o ConnectTimeout=10"), Lit("--"), Any, Lit(".")]],
        env: [("SSH_AUTH_SOCK", Caller)], dirs: [("receipts", "$RUN_PARENT")])),
])
EOF
"$HIRSEL" build tools/store-soak --frozen --no-debug-bundle \
  --entry local/store_soak@1/main/sync_receipts --grant Clock --grant Stderr \
  --grant Env=SSH_AUTH_SOCK --dir "$RUN_PARENT" --grant "Exec=target/soak-rsync.hdata rsync" -o target/soak-sync
target/soak-sync "--hirsel-exec=target/soak-rsync.hdata rsync" USER@HOST:/absolute/run/receipts control/receipts
```

The client pulls every 30 seconds, checks the receipt chain after each successful transfer and stops on a verified `complete` or `failed` receipt. A broken chain or a transfer that fails or exceeds 45 seconds stops the client with an error. Run `"$BIN/soak" check --live control/receipts` from the run parent to check the current prefix. During a measured run, `"$BIN/soak" evaluate --live measured/receipts envelopes.json` also applies the frozen limits. It reports ceilings and slopes as not yet observable until enough samples after hour 2 exist.

After 24 hours, run `"$BIN/soak" freeze control/receipts envelopes.json` from the run parent. Use `measured envelopes.json` to start a 72-hour run with the same executable, host and workload. Compare complete measured receipts with `"$BIN/soak" evaluate measured/receipts envelopes.json` from the run parent. Each full day includes two-hourly Place B crashes, isolated pressure at hour 12 and a sample every hour.

Each operation writes a row with a declared secondary index, replaces a multi-chunk blob, rewrites two rows of an 8 MiB cold table and trims a Memory-resident event log. The rows, index, cold table and blobs are Tiered, and the cold table does not fit the page cache beside the writer and reader pins, so old rows are read back from packs. Each operation also runs a few `tend` quanta. Every sixteenth operation takes a snapshot, which a task reads again eight operations later while commits continue.

The Store contents are checked against a separately maintained model: the commit chain, the rows, the index entries, a digest of each cold group, the SHA-256 of each blob and the trimmed events. Every run ends by closing both Places, running `hirsel store verify` on a copy of each Store, reopening them and measuring again. The run passes only if both reopen with no recovered work and Place A kept installing background cuts, reading cold pages and rereading snapshots after its first sample.
At each quiescent point the sampler uses Linux anonymous PSS and private clean, dirty and huge-page RSS from `smaps_rollup`. It records the full PSS and RSS alongside them. Allocated Store bytes exclude preserved copies. The limit on Store resident charge is 768 MiB. The declared absolute runtime ceilings are 2 GiB private PSS and RSS, 4,096 VMAs, 4× allocated-to-logical Store bytes, 512 pack files and 1,000 ms rolling p99. Frozen noisy limits come from hours 3 through 24. Hourly slopes are medians over all pairs of samples. Private memory may rise at most 1 MiB/h and p99 at most 0.5 ms/h, less where the control was steadier. VMAs and space amplification may rise only by the noise of the control. A control that drifts past these limits cannot be frozen. Envelopes frozen before these limits existed are refused, so run a new control. Exact checks run at each post-drain sample.

Both Stores use the Directory backend. Place A also exercises the Store branch follower on a temporary fork each cycle; Place B takes the crash and pressure checks of Directory recovery. The Bucket host-stream janitor needs a separate workload with an attached Bucket authority and stream slot.
