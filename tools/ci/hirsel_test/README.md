# hirsel_test

Runs the declarative CI law suites through `hirsel test` and writes the `hirsel-ci-test/1`
receipt, the failed-label list and the executed-body count. It replaces `tools/ci/hirsel_test.py`.

`hirsel run` reaches the CLI only through `std.exec`. The CLI is the `hirsel` profile in a
policy written per job. The runner's scratch directory is a link inside the checkout, because a
served run only takes relative `--dir` grants. Run it from the checkout root:

```bash
HIRSEL_BIN=...                      # the hirsel under test
work=target/hirsel-test; mkdir -p "$work"
image=$(realpath "$HIRSEL_BIN"); sha=$(sha256sum "$image" | cut -d' ' -f1)
scratch=$(mktemp -d "${HIRSEL_LAWS_SCRATCH_DIR:-/dev/shm}/hirsel-test.XXXXXXXX")
ln -sfn "$scratch" "$work/scratch"
exporter=""
[[ -n "${HIRSEL_CONFIG_EXPORTER:-}" ]] && exporter=", (\"HIRSEL_CONFIG_EXPORTER\", Fixed(\"$HIRSEL_CONFIG_EXPORTER\"))"
printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", sha256: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("%s")), ("HOME", Fixed("%s")), ("HIRSEL_CACHE_DIR", Caller), ("TMPDIR", Caller)%s], dirs: [("repo", "%s")])),])\n' \
  "$image" "$sha" "$PATH" "$HOME" "$exporter" "$PWD" > "$work/exec.hdata"
"$HIRSEL_BIN" run tools/ci/hirsel_test --offline --grant Stdout --grant Stderr --grant Tasks \
  --grant "Exec=$work/exec.hdata hirsel" --dir . --dir "$work/scratch" -- \
  --root "$PWD" --scratch "$scratch" --hirsel "$HIRSEL_BIN" --hirsel-sha256 "$sha" \
  --suite-group store-runner-nightly --part 3/16 --cache-dir "$RUNNER_TEMP/hirsel-cache" \
  --report "$work/report.json" --labels "$work/labels.json" --bodies "$work/bodies" --allow-known-reds
```

`--report`, `--labels` and `--bodies` must be paths inside the checkout. `--cache-dir` may be
absolute. The run has no Clock, so the receipt carries no `wall_ms`.

The laws run with `hirsel test tools/ci/hirsel_test --all`.
