# Saved build cache history laws

Stage the build cache's own lock, setup, packs, history and saved parses in an
empty directory so their laws run on a simulated disk without pulling in the
rest of the compiler or launcher. Run from the checkout root in Bash with
`HIRSEL` pointing at the native CLI.

```bash
set -euo pipefail
mkdir -p target
scratch=$(mktemp -d target/launch-XXXXXX)
trap 'rm -rf "$scratch"' EXIT
dir="$scratch/history"
mkdir "$dir"
"$HIRSEL" build tools/tests/launch --frozen --grant "ReadOnlyDir=$PWD" \
  --dir "$PWD/$dir" --grant Stdin --grant Stdout --grant Stderr -o "$scratch/stage"
"$scratch/stage" history > "$scratch/history.args"
"$HIRSEL" lock "$dir" --offline
mapfile -t selection < "$scratch/history.args"
test "${#selection[@]}" -gt 0
"$HIRSEL" test "$dir" --all --frozen --rerun --no-cache-write \
  -j 2 --test-timeout 30 --grant Tasks --sim --seeds 16 "${selection[@]}"
```

History runs the build cache's own lock, setup, packs, history and saved parses on a
simulated disk, cut from the modules that also hold the compiler. `history/`
stands in for the checker, the native writer and the launcher. Two builds are
stopped before each write, with and without a power cut, every saved file is
damaged in turn, four builds share a cache too small for them, two test programs
of one package are saved at once, and one build asks for what another is saving. Each answer must
be the bytes a build makes or nothing, and a save that returned before a stop still answers after it.

A save, a compaction and an emptying are each stopped before every write, and the first two also
lose power: the history must open at the root before the step or the one after it. Eight builds and
eight publishers, some killed with a slot in hand, share the publisher slots.

It also runs the store of recorded test passes: what a later run reads of earlier
ones, and that a host whose processor is unknown leaves nothing.
