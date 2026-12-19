# Flow inputs

Inputs for the `runners/flows` rows in tools/perf: `scalar/` is the one-word Wasm compute package
that the `wasm-fresh-reused` flow builds, and `wasm.mjs` times a fresh instance against a reused one
under Node (`node wasm.mjs MODULE COUNT`, or `--check` for the identity check alone).
