# hirsel-test

The `hirsel-test` subcommand of `tools/ci/cli` runs the declarative CI law suites through
`hirsel test` and writes the `hirsel-ci-test/1` receipt, the failed-label list and the
executed-body count.

`hirsel run` reaches the CLI only through `std.exec`. The CLI is the `hirsel` profile in a
policy written per job. The runner's scratch directory is below the checkout, because a served
run only takes relative `--dir` grants and opens no symlink out of them. Run it from the checkout
root:

```bash
HIRSEL_BIN=...                      # the hirsel under test
work=target/hirsel-test; mkdir -p "$work"
image=$(realpath "$HIRSEL_BIN"); sha=$(sha256sum "$image" | cut -d' ' -f1)
printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", sha256: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("%s")), ("HOME", Fixed("%s")), ("HIRSEL_CACHE_DIR", Caller), ("HIRSEL_MAX_JOBS", Fixed("2")), ("TMPDIR", Caller)], dirs: [("repo", "%s")])),])\n' \
  "$image" "$sha" "$PATH" "$HOME" "$PWD" > "$work/exec.hdata"
"$HIRSEL_BIN" run tools/ci/cli --offline --grant Stdout --grant Stderr --grant Tasks \
  --grant "Exec=$work/exec.hdata hirsel" --dir . -- hirsel-test \
  --root "$PWD" --scratch "$work/scratch" --hirsel "$HIRSEL_BIN" --hirsel-sha256 "$sha" \
  --suite-group store-runner-nightly --part 3/16 --rerun -j 2 --cache-dir "$HOME/.cache/hirsel" \
  --report "$work/report.json" --labels "$work/labels.json" --bodies "$work/bodies" --allow-known-reds
```

`--report`, `--labels` and `--bodies` must be paths inside the checkout. `--cache-dir` may be
absolute. The run has no Clock, so the receipt carries no `wall_ms`.

All named suites force fresh execution. Known failures cannot excuse absent, ignored,
cached or unobserved bodies. The 16 nightly parts must report all 54 distinct suites.

The laws run with `hirsel test tools/ci/cli --all`.

Use `--suite-group direct-pr --seed 15485863` for focused Direct checks or
`--suite-group direct-nightly --seed N` for both full packages. Each group compares
registered source declarations with native discovery before running any selected
body in that package. Both require fresh execution and matching seeds. The minimum
inventories are 2,099 compiler laws and 239 packed-place laws.

Nightly runs both packages with the workflow run number and repeats the focused
suite with fixed seeds 15485863 and 32452843. To replay a run, use the same checkout
and compiler and replace the suite and part arguments above with a line from
`seeds.txt` in the `direct-law-replays` artifact. The adjacent JSON reports record
the compiler identity, selected definitions and verdicts.
