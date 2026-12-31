# Installed optimization checks

This program follows one kernel through an installed `hirsel`, the way a consumer would: find the
hotspot, check a rewrite of it, then compare release builds. Run the verification checks explicitly.

Run from the checkout root. The host must let you sample your own processes
(`kernel.perf_event_paranoid` of 2 or less).

```bash
set -eu
h=$(realpath "$HIRSEL_BIN")
mkdir -p target
work=$(mktemp -d target/optimization.XXXXXXXX)
mkdir "$work/files"
"$h" run tools/ci/exec_policy --offline --grant Stdout --grant Stderr -- optimization \
  "image=$h" "sh=$(realpath /bin/sh)" "home=$HOME" "cache=${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}" \
  "work=$PWD/$work/files" > "$work/exec.hdata"
"$h" run tools/tests/optimization --frozen --grant Tasks --grant Stderr \
  --grant "Exec=$work/exec.hdata hirsel,shell" --dir . --dir "$work/files" -- hotspot costs shared code residue unmatched rewrite release
```

Name one or more checks. Each needs a fresh work directory if it is run twice.

| check | proves |
|---|---|
| `hotspot` | The kernel ranks first, its samples stay apart from its static cost, and the capture names the built image. Debug data of another image is refused and leaves no capture. A path that two files share is refused, and the full path selects one. |
| `keys` | Length-prefixed key comparisons agree with an independent checksum on hot, sequential and scattered data. A width-only scan and a sliding window over integers serve as controls. |
| `costs` | A copy the caller needs is `required`, and a copy made to read one word is not. Counted executions are exact, uncounted ones are null, and a file with no capture or no debug data never reports zero. |
| `shared` | Two programs that spend their time in one library report the same operation for its copies. No sample counts for two rows in `exclusive`, though nested rows share `with_callees`. |
| `code` | `prof annotate --code` shows the kernel's division at its source line, apart from the samples, and refuses debug data of another image. |
| `residue` | `prof residue` reports the open nonzero-divisor fact of the kernel's division and refuses a malformed module path. |
| `unmatched` | `prof annotate` refuses a selector that matches nothing. |
| `rewrite` | Replay alone never proves an equivalent rewrite. A wrong one gets an input that separates the two bodies. A loop stays unproved. Evidence from before a dependency changed, or with another rule, is refused. Gathering evidence leaves the ordinary image unchanged. |
| `release` | A candidate with the same answers and more divisions shows a loss in samples and static cost, on the tuning input and on a held-out one. Once a build's save is done, a later ordinary build reuses its executable, byte for byte. |
| `proof` | A planned contract stays open until Lean elaborates it. The pinned checker then proves the rewrite, in `verify --maintain` and `verify --recheck`, and refuses the proof for an image built after a dependency changed. |

For a focused native measurement, pass `keys` as the sole check. Each line in `$work/files/keys.txt`
records the mode, checksum and kernel nanoseconds. The staged package at `$work/files/keys` accepts
`hot`, `linear`, `scattered`, `width` or `stencil`. Compare identical modes between compiler builds.
The two large modes traverse the same 48 MiB of records in different orders, using the same number
of comparisons. Setup and verification are outside the timer.

To rank what the two programs of `shared` could avoid, with each program weighed the same and
`data` set to the data directory of [hirsel-perf](../../perf/README.md):

```bash
for p in tally route; do
  "$h" prof costs "$work/files/$p.hprof" --limit 100000 --json > "$data/$p.json"
done
hirsel-perf codegen-census costliest --observed tally.json route.json
```

`proof` also needs a kit staged with `--proof-checker` (see
[checked IR verification](../../../docs/checked-ir-verification.md)). Add
`"lake=$(realpath "$(command -v lake)")"` to the `exec_policy` invocation, grant
`Exec=$work/exec.hdata hirsel,lake`, and pass only `proof` after `--` to the
optimization program. The check confirms that an invalid maintenance report
cannot supply a verdict or change the provenance of a fresh kernel recheck.

`release` compares sampled CPU time with a wide margin. It is not a benchmark. Use
[hirsel-perf](../../perf/README.md) for paired timing.
