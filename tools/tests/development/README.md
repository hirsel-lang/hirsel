# Development consumer laws

Run on Linux x86-64 from the checkout root with the native compiler. The
Exec profile restricts the child compiler to the disposable metadata and
Store evaluation packages.

```bash
set -euo pipefail
h=$(realpath "${HIRSEL_BIN:-$HOME/.cache/hirsel/self-host/hirsel}")
cache=${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}
mkdir -p target
scratch=$(mktemp -d target/development-XXXXXX)
trap 'rm -rf "$scratch"' EXIT
work="$PWD/$scratch"
policy="$scratch/exec.hdata"
cat > "$policy" <<EOF
exec_v1.Policy(profiles: [("hirsel", Profile(
  image: "$h", argv0: "$h",
  args: [[Lit("check"),Lit("metadata"),Lit("--frozen")],[Lit("test"),Lit("metadata"),Rest]],
  env: [("HOME",Fixed("$HOME")), ("PATH",Fixed("/usr/bin:/bin")), ("HIRSEL_CACHE_DIR",Fixed("$cache"))],
  dirs: [("work","$work")]))])
EOF
"$h" build tools/tests/development --frozen --grant Tasks --grant "Exec=$policy hirsel" \
  --grant "ReadOnlyDir=$PWD" \
  --dir "$work" --grant Stderr -o "$scratch/gate"
"$scratch/gate" "--hirsel-exec=$policy hirsel" metadata
```

The metadata gate checks the original program before introducing one
invalid change at a time. It also checks that a taped test cannot use
live metadata. The [Linux x86-64 oracle](../git-credential.c) gives the
build commands for comparing the standalone image with system stat calls
and checking the scoped assembly implementation.
