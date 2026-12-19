# Workspace diagnostics benchmark

The weekly `weekly/workspace-mcp/session` row (`tools/perf/suites/weekly.hirsel`) runs this
benchmark on a Boat guest with an installation prefix containing `hirsel`:

```sh
hirsel-perf "--hirsel-exec=exec.policy PROFILES" run weekly/workspace-mcp
```

It generates a workspace locally with three members (`first`, `second`,
`third`) that call every generated published pin (12 pins), plus a single-member `control` package
with no pins. Each pin exports 240 functions and is staged into the benchmark's
local package store.

Each line measures one `hirsel check --tests --json` invocation over either
`control` or the multi-member workspace, verifying zero diagnostics.
