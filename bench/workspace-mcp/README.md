# Workspace diagnostics benchmark

Run on Linux with an installation prefix containing `hirsel`. From a prepared
checkout, assemble a disposable prefix and run the benchmark with the build
finished.

```sh
set -eu
prefix=$(mktemp -d)
install=$(.buck2/bin/buck2 build //:board-served-install --show-full-simple-output)
cp -R "$install/." "$prefix/"
chmod -R u+w "$prefix"
python3 -B bench/workspace-mcp/run.py "$prefix" --rounds 3
rm -r "$prefix"
```

The driver generates a workspace locally with three members (`first`, `second`,
`third`) that call every generated published pin (default 12 pins; `--pins 10`
or `--pins 13` compare adjacent sizes), plus a single-member `control` package
with no pins. Each pin exports 240 functions and is staged into the benchmark's
local package store.

Each line measures one `hirsel check --tests --json` invocation over either
`control` or the multi-member workspace, verifying zero diagnostics by default
or the expected `LANG-11` mismatch when `--test-error` is passed.
