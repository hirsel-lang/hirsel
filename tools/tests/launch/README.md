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
for mode in issued registry admission depot; do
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
  esac
  mapfile -t selection < "$scratch/$mode.args"
  test "${#selection[@]}" -gt 0
  "$HIRSEL" test "$dir" --all --frozen --backend direct --rerun --no-cache-write \
    -j 2 --test-timeout 30 "${flags[@]}" "${selection[@]}"
done
```

The issued suite runs six launch and producer tests. Registry runs six policy
tests and two refused installations. It stages the proxy selector with the
private synthetic header fixture. Admission checks both the reached entry and
the real publication verifier. Depot runs three cases with the full client.
