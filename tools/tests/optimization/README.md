# Installed optimization checks

This program follows one kernel through an installed `hirsel`, the way a consumer would: find the
hotspot, check a rewrite of it, then compare release builds.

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
  --grant "Exec=$work/exec.hdata hirsel" --dir . --dir "$work/files" -- hotspot costs rewrite release
```

Name one or more checks. Each needs a fresh work directory if it is run twice.

Nightly runs these:

| check | proves |
|---|---|
| `hotspot` | The kernel ranks first, its samples stay apart from its static cost, and the capture names the built image. Debug data of another image is refused and leaves no capture. A path that two files share is refused, and the full path selects one. |
| `costs` | A copy the caller needs is `required`, and a copy made to read one word is not. Counted executions are exact, uncounted ones are null, and a file with no capture or no debug data never reports zero. |
| `rewrite` | Replay alone never proves an equivalent rewrite. A wrong one gets an input that separates the two bodies. A loop stays unproved. Evidence from before a dependency changed, or with another rule, is refused. Gathering evidence leaves the ordinary image unchanged. |
| `release` | A candidate with the same answers and more divisions shows a loss in samples and static cost, on the tuning input and on a held-out one. A later ordinary build reuses its artifact and is byte-identical. |

The installed toolchain does not serve these yet. Move a check into the nightly step when it passes.

| check | waits for |
|---|---|
| `code` | `prof annotate --code`, with `--debug` to name detached debug data |
| `residue` | `prof residue`, which must report the open nonzero-divisor fact of the kernel's division |
| `unmatched` | a refusal from `prof annotate` when a selector matches nothing. It prints no rows and exits 0. |
| `proof` | the pinned `con-leche` checker and checked IR base in the installed toolchain, and a `verify --maintain` that completes a proof with them |

`release` compares sampled CPU time with a wide margin. It is not a benchmark. Use
[hirsel-perf](../../perf/README.md) for paired timing.
