# law_board

Runs each `core/programs` workspace member's laws through `hirsel test --rerun` and publishes the
red labels and the count of members that completed a body. A red `law:<definition>` records the test
outcome. The separate `law:<definition>:evidence` label records missing evidence and cannot
be waived by the tier's known-red list. A passing test keeps its PROG-4 outcome even when
the board reports an evidence loss.

`evidence.hirsel` declares required positive model closures and coverage labels by workspace
member and exact definition. A single fresh observation must contain each required count
as a positive integer. Missing tests, unobserved runs, cached results and depth cuts cannot
supply that evidence. Expected counterexamples and per-seed probes have different obligations.
Update the declarations alongside any change to a required model or coverage label.

While members run, the labels file ends in `law:board:infra`, so a board cut off part way is red
and keeps the reds it has already found. When it finishes, the file holds only the members' reds.
The exit is 1 if any label remains.

`hirsel run` reaches the CLI only through `std.exec`, using the `hirsel` profile from a policy
written for each job. A served run only takes relative `--dir` grants, so each member's TMPDIR
parent is reached through a link inside the checkout. Output paths must be inside the checkout.
Run it from the checkout root (linux-full's "Run the part's workspace members' laws" step):

```bash
work=target/law-board
mkdir -p "$work"
image=$(realpath "$HIRSEL_BIN"); sha=$(sha256sum "$image" | cut -d' ' -f1)
scratch=$(mktemp -d "$RUNNER_TEMP/law-board.XXXXXXXX")
ln -sfn "$scratch" "$work/scratch"
printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", sha256: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("%s")), ("HOME", Fixed("%s")), ("HIRSEL_MAX_JOBS", Fixed("2")), ("TMPDIR", Caller)], dirs: [("repo", "%s")])),])\n' \
  "$image" "$sha" "$PATH" "$HOME" "$PWD" > "$work/exec.hdata"
"$HIRSEL_BIN" run core/tools/law_board --offline --grant Stdout --grant Stderr \
  --grant "Exec=$work/exec.hdata hirsel" --dir . --dir "$work/scratch" -- \
  --root "$PWD" --scratch "$scratch" --logs "$work/logs" --test-cache target/law-board-cache \
  --labels "$work/labels.json" --part "$PART/8" --bodies "$work/bodies.json"
```

Set `PART` to the matrix part, and upload `target/law-board/labels.json` and
`target/law-board/bodies.json`. `--packages M,M..` limits the run to the named members before
`--part` applies; it is for debugging.

The laws run with `hirsel test core/tools/law_board --all`.
