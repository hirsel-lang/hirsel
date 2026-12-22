# Installed optimization checks

This program follows one kernel through an installed `hirsel`, the way a consumer would: find the
hotspot, check a rewrite of it, then compare release builds. Nightly runs every check.

Run from the checkout root. The host must let you sample your own processes
(`kernel.perf_event_paranoid` of 2 or less).

```bash
set -eu
h=$(realpath "$HIRSEL_BIN")
mkdir -p target
work=$(mktemp -d target/optimization.XXXXXXXX)
mkdir "$work/files"
printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("/usr/bin:/bin")), ("HOME", Fixed("%s")), ("HIRSEL_CACHE_DIR", Fixed("%s"))], dirs: [("work", "%s")]))])\n' \
  "$h" "$HOME" "${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}" "$PWD/$work/files" > "$work/exec.hdata"
"$h" run tools/tests/optimization --frozen --grant Tasks --grant Stderr \
  --grant "Exec=$work/exec.hdata hirsel" --dir . --dir "$work/files" -- hotspot costs shared code residue unmatched rewrite release
```

Name one or more checks. Each needs a fresh work directory if it is run twice.

| check | proves |
|---|---|
| `hotspot` | The kernel ranks first, its samples stay apart from its static cost, and the capture names the built image. Debug data of another image is refused and leaves no capture. A path that two files share is refused, and the full path selects one. |
| `costs` | A copy the caller needs is `required`, and a copy made to read one word is not. Counted executions are exact, uncounted ones are null, and a file with no capture or no debug data never reports zero. |
| `shared` | Two programs that spend their time in one library report the same operation for its copies. No sample counts for two rows in `exclusive`, though nested rows share `with_callees`. |
| `code` | `prof annotate --code` shows the kernel's division at its source line, apart from the samples, and refuses debug data of another image. |
| `residue` | `prof residue` reports the open nonzero-divisor fact of the kernel's division and refuses a malformed module path. |
| `unmatched` | `prof annotate` refuses a selector that matches nothing. |
| `rewrite` | Replay alone never proves an equivalent rewrite. A wrong one gets an input that separates the two bodies. A loop stays unproved. Evidence from before a dependency changed, or with another rule, is refused. Gathering evidence leaves the ordinary image unchanged. |
| `release` | A candidate with the same answers and more divisions shows a loss in samples and static cost, on the tuning input and on a held-out one. A later ordinary build reuses its artifact and is byte-identical. |
| `proof` | A planned contract stays open until Lean elaborates it. The pinned checker then proves the rewrite, in `verify --maintain` and `verify --recheck`, and refuses the proof for an image built after a dependency changed. |

To rank what the two programs of `shared` could avoid, with each program weighed the same and
`data` set to the data directory of [hirsel-perf](../../perf/README.md):

```bash
for p in tally route; do
  "$h" prof costs "$work/files/$p.hprof" --limit 100000 --json > "$data/$p.json"
done
hirsel-perf codegen-census costliest --observed tally.json route.json
```

`proof` also needs a kit staged with `--proof-checker` (see
[checked IR verification](../../../docs/checked-ir-verification.md)) and a second profile, `lake`,
that names the pinned Lean toolchain's `lake` with the same `work` directory. Grant it with
`Exec=$work/exec.hdata hirsel,lake`.

`release` compares sampled CPU time with a wide margin. It is not a benchmark. Use
[hirsel-perf](../../perf/README.md) for paired timing.
