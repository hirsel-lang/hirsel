# Matched Rust twins

The reviewed matched twins are a frozen external control. They no longer live in
this tree. `sources.tsv` pins each file by upstream revision, name and SHA-256.

- Buck fetches the pinned bytes as `//:langarena-matched-<name>`, and
  `//:langarena-matched` provides the whole set as one directory.
- The libtests `langarena-rust-json-tests` and `langarena-rust-compress-merge-tests`
  compile those bytes.
- `test-langarena` reads them through `HIRSEL_LANGARENA_MATCHED`.

`core/langarena/run.py --matched-source <dir>/<task>.rs` checks the twin and
every `mod` sibling against `sources.tsv`. It refuses an unpinned, missing or
altered file before it writes any output, and records the pins in the report as
`matched_pins`.

To extract the control offline from any clone of `hirsel-lang/hirsel`:

    control=/path/outside/the/repo/rust-matched
    mkdir -p "$control"
    while IFS=$'\t' read -r revision name sha256; do
      git -C <hirsel-clone> show "$revision:core/langarena/rust-matched/$name" > "$control/$name"
      echo "$sha256  $control/$name"
    done < core/langarena/rust-matched/sources.tsv | sha256sum -c

Compile a twin with the repository rustc, edition 2024, for `x86_64-unknown-linux-gnu`,
with overflow checks on and one codegen unit. See `core/langarena/README.md`.

`matmul.rs` and `support.rs` stay in the tree for now, because
`bench/multicore/rust/src/bin/s0.rs` includes them by path. Until then,
`langarena-rust-support` compiles the in-tree `support.rs`; its bytes equal the
pin. Remove both files in one cut once that suite reads the pinned control.
