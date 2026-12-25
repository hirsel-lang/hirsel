# Private launch laws

Stage the launch hooks in an empty directory so the test issuer and synthetic
proxy headers stay out of production packages. Run from the checkout root in
Bash with HIRSEL pointing at the native CLI. Each selection is explicit.
Only the depot laws have loopback authority.

```bash
set -euo pipefail
mkdir -p target
scratch=$(mktemp -d target/launch-XXXXXX)
trap 'rm -rf "$scratch"' EXIT
for mode in issued registry admission depot history; do
  dir="$scratch/$mode"
  mkdir "$dir"
  "$HIRSEL" build tools/tests/launch --frozen --grant "ReadOnlyDir=$PWD" \
    --dir "$PWD/$dir" --grant Stdin --grant Stdout --grant Stderr -o "$scratch/stage-$mode"
  "$scratch/stage-$mode" "$mode" > "$scratch/$mode.args"
  "$HIRSEL" lock "$dir" --offline
  flags=()
  case "$mode" in
    admission) dir="$dir/hirsel-code-admission" ;;
    registry) flags=(--grant Clock --grant Random --grant Tasks) ;;
    depot) flags=(--grant Clock --grant Random --grant Tasks --grant Net) ;;
    history) flags=(--grant Tasks --sim --seeds 16) ;;
  esac
  mapfile -t selection < "$scratch/$mode.args"
  test "${#selection[@]}" -gt 0
  "$HIRSEL" test "$dir" --all --frozen --rerun --no-cache-write \
    -j 2 --test-timeout 30 "${flags[@]}" "${selection[@]}"
done
```

The issued suite runs six launch and producer tests. Registry runs six policy
tests and two refused installations. It stages the proxy selector with the
private synthetic header fixture. Admission checks both the reached entry and
the real publication verifier. Depot runs three cases with the full client.

History runs the build cache's own lock, setup, packs, history and saved parses on a
simulated disk, cut from the modules that also hold the compiler. `history/`
stands in for the checker, the native writer and the launcher. Two builds are
stopped before each write, with and without a power cut, every saved file is
damaged in turn, four builds share a cache too small for them, two test programs
of one package are saved at once, and one build asks for what another is saving. Each answer must be the bytes a build makes or nothing.

It also runs the store of recorded test passes: what a later run reads of earlier
ones, and that a host whose processor is unknown leaves nothing.
