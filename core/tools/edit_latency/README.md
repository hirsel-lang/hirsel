# Edit latency

From the checkout root, use the absolute path to the native kit CLI for
`HIRSEL`. The dev command creates a new `target/dev-fixture` workspace.
Choose release `0` through `4`, `diff` to register both transactions or
`watch` to change the first transaction result. Move the workspace aside
before generating another variant.

```bash
"$HIRSEL" run core/tools/edit_latency --frozen -- dev diff
"$HIRSEL" lock target/dev-fixture --offline --package-store core/vendor
"$HIRSEL" test core/tools/edit_latency --all --filter edit_fixture_ --frozen \
  --fixture dev=core/tools/edit_latency/fixtures
```

For the checked LSP measurement, merge the trace and protocol at the server
so the client can verify publication order. The client records observations
on stderr and requires five samples for each path in this example.

```bash
set -eo pipefail
tool="$PWD/target/edit-latency"
lsp="$(dirname "$HIRSEL")/toolchain/lsp"
mkdir -p target
"$HIRSEL" build core/tools/edit_latency --frozen -o "$tool"
(
  cd "$(mktemp -d "$PWD/target/edit-latency.XXXXXXXX")"
  "$tool" fixture 5
  "$HIRSEL" lock . --offline
  mkfifo requests
  "$lsp/hirsel-lsp" "$lsp/std@1/src" --stats <requests 2>&1 |
    "$tool" "$PWD" 5 >requests
)
```
