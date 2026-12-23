# Store checks

Run from the checkout root with a protected Linux x86-64 Hirsel kit. The read-only check compares the current format's Directory, Bucket, logical dumps and Zstd1 vectors with the Store module and package manifest.

```bash
export HIRSEL_MAX_JOBS=2
H=$(realpath "${HIRSEL_BIN:-$HOME/.cache/hirsel/self-host/hirsel}")
P=tools/ci/store_checks
E=local/store_checks@1/main
W=target/store-checks
mkdir -p "$W"
"$H" build "$P" --frozen --entry "$E/check" --grant ReadOnlyDir=core/programs/store \
  --grant Stdout --grant Stderr -o "$W/check"
"$W/check"
```

Generate the Exec policy again whenever the compiler, system tools or checkout path changes. The refusal controls and two-build scenario use the locked Store dependency graph. Each build of the scenario has the same package identity and data directory. Only the helper used by the decoder changes.

```bash
"$H" build "$P" --frozen --entry "$E/policy" --dir . \
  --grant "ReadOnlyDir=$(dirname "$H")" --grant ReadOnlyDir=/usr/bin --grant Stderr -o "$W/policy"
"$W/policy" "$PWD" "$HOME" "$H"
driver=("$H" run "$P" --frozen --dir . --grant Tasks --grant Clock --grant Stdout --grant Stderr)
"${driver[@]}" --grant "Exec=$W/build.hdata hirsel" -- controls
"${driver[@]}" --grant "Exec=$W/build.hdata hirsel" -- scenario via-helper
```

After a disk format change, run `freeze` to replace the corpus and generated source. Don't refreeze for a compiler change that only moves extractor revisions: `test_frozen_format_corpus` migrates those indexes. To derive just the interop vectors from the committed packs, use `zstd1`. Both require the system zstd CLI.

```bash
"${driver[@]}" --grant "Exec=$W/build.hdata hirsel,zstd" -- freeze
"$W/check"
```

## W2

Use the private W2 shell built by [the nightly driver](../../nightly-vopr.sh). The driver binds the writable night and read-only last-green directories separately. Pass their absolute paths to the fixture for dump and load.

```bash
night="$PWD/$W/night"
saved="$PWD/$W/last-green-w2"
mkdir -p "$night" "$saved"
"${driver[@]}" --grant "Exec=$W/build.hdata hirsel,chmod" -- prepare "$PWD" "$HIRSEL_STORE_CRASH_RUNTIME"
"$H" build "$P" --frozen --entry "$E/w2" --grant ReadOnlyDir=core/programs/store \
  --dir "$night" --grant "ReadOnlyDir=$saved" --grant Tasks --grant Clock --grant Random \
  --grant Stdout --grant Stderr --grant "Exec=$W/w2.hdata disk,journal" -o "$W/w2"
w2=("$W/w2" "--hirsel-exec=$W/w2.hdata disk,journal")
"${w2[@]}" smoke
"${w2[@]}" reopen "$saved"
"${w2[@]}" capture "$night" "$(git rev-parse HEAD)"
```

`clean` runs every cut, including zero and the uncut endpoint. `sweep FIRST_SEED` uses four consecutive damage seeds per cut. Both accept `--scenario NAME`. The W2 shell runs every task on one worker, so a scenario's cut count is the same on every run and a cut number always names the same crash. A run that finishes before its cut exits 120 with `W2 cut N was not reached: M steps, completed` and fails the command. Capture samples at most 16 cuts per scenario and 24 for install, keeping both endpoints and their neighbors. Only a green nightly verdict promotes the staged set. Exit 35 during the read phase identifies a refused disk format. Other errors fail the retired-format check.

## Store laws

The S1 shards and release smoke selection live in [the native suite definitions](../cli/hirsel_test/suites.hirsel). Run the R6 physical page bounds and the Runner park law directly. The four scheduling laws use simulated providers and the native test scheduler.

```bash
common=(--libraries core --package-store core/vendor --frozen --all -j 2 --test-timeout 300 --rerun --grant Tasks)
"$H" test core/programs/store "${common[@]}" --grant Fs --grant Clock --grant Random \
  --exact store@1/store/disk_r6_page_bounds
"$H" test core/programs/runner "${common[@]}" --grant Random --exact runner@1/steps/journal_test_steps_park
"$H" test core/programs/store "${common[@]}" --grant Env --sim --seeds 32 \
  --exact store@1/store/follow_schedules --exact store@1/store/journal_scheduled_group \
  --exact store@1/store/journal_scheduled_rotate --exact store@1/store/journal_scheduled_ack
```
