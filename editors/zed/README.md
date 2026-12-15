# Hirsel for Zed

Install Hirsel and add the executable to PATH. For a checkout, run
`zed: install dev extension` from Zed's command palette and select
`editors/zed`. Zed builds the extension with the Rust toolchain and
`wasm32-wasip2` target pinned in `rust-toolchain.toml`, and fetches and builds the
source and configuration Tree-sitter grammars from the revisions in
`extension.toml`. Zed opens `.hirsel` (including `app.hirsel` composition files) and `.hcfg`
files as Hirsel Config and uses the Hirsel
server for diagnostics, hover, completion, and formatting.

To format Hirsel buffers when you save, add this to your Zed settings.

```json
{
  "languages": {
    "Hirsel": {
      "formatter": "language_server",
      "format_on_save": "on"
    },
    "Hirsel Config": {
      "formatter": "language_server",
      "format_on_save": "on"
    }
  }
}
```

To take a newer grammar, update the pinned revision in `extension.toml` to a
published commit and run `scripts/stage-queries.sh`, which stages the common
highlights and injections from that revision. Use `scripts/stage-queries.sh --check`
to compare the staged queries with the pinned revision's files. Zed requires an
injection capture when a query file exists, so the script omits a comment-only
injections file.
