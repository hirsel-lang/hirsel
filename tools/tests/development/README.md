# Development consumer laws

Run on Linux x86-64 from the checkout root with the native compiler and the
pinned static linker and Zig libSystem.tbd already in the download cache.
The Exec profile restricts the child compiler to the two Darwin commands
and the disposable resolver and metadata packages. The symlink points outside the work
directory at the actual pinned download.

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
  image: "$h", sha256: "$(sha256sum "$h" | cut -d' ' -f1)", argv0: "$h",
  args: [[Lit("self-host"),Lit("darwin-tbd"),Rest],[Lit("self-host"),Lit("darwin-link"),Rest],
         [Lit("lock"),Lit("delivery"),Rest],[Lit("run"),Lit("delivery"),Rest],
         [Lit("check"),Lit("metadata"),Lit("--frozen")],[Lit("test"),Lit("metadata"),Rest],
         [Lit("lock"),Lit("resolver"),Rest],[Lit("test"),Lit("resolver"),Rest]],
  env: [("HOME",Fixed("$HOME")), ("PATH",Fixed("/usr/bin:/bin")), ("HIRSEL_CACHE_DIR",Fixed("$cache"))],
  dirs: [("work","$work")]))])
EOF
"$h" build tools/tests/development --frozen --grant Tasks --grant "Exec=$policy hirsel" \
  --grant "ReadOnlyDir=$PWD" --grant "ReadOnlyDir=$cache/native-kit/downloads" \
  --dir "$work" --grant Stderr -o "$scratch/gate"
pin=$(awk '$1 == "static_lld" {print $2}' tools/native-toolchain/llvm-23.lock)
test -f "$cache/native-kit/downloads/$pin"
ln -s "$cache/native-kit/downloads/$pin" "$work/alias"
for mode in metadata resolver darwin; do
  "$scratch/gate" "--hirsel-exec=$policy hirsel" "$PWD" "$mode" "$work"
done
```

The resolver gate checks the worker's exact cleanup sequence, injected row
failure and substituted token. It runs all 18 resolver cases before and after
a wrong-tag control. The Darwin gate verifies the generated stub and cached
linker, then checks the specific refusal for a same-size edit, missing file,
external symlink and wrong requested digest.

The metadata gate checks the original program before introducing one
invalid change at a time. It also checks that a taped test cannot use
live metadata. The [Linux x86-64 oracle](../git-credential.c) gives the
build commands for comparing the standalone image with system stat calls
and checking the scoped assembly implementation.
