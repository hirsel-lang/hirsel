# Hirsel Tree-sitter grammar

Run the Hirsel CLI corpus checker from the repository root to fetch the pinned
Tree-sitter CLI 0.25.10 (`tree-sitter fetch linux-x64`) and verify queries,
reserved/contextual words, `core/**/*.hirsel`, docs fences, and `*.hdata`
files (`tree-sitter check`) via `tools/ci/cli` and `tools/ci/exec_policy`.

Run these development commands from this directory with Tree-sitter CLI
0.25.10 and `ts_query_ls` 3.16.0 installed.

```sh
tree-sitter generate
tree-sitter test
tree-sitter build -o "${TMPDIR:-/tmp}/hirsel.so"
ts_query_ls check -f queries/ data/queries/ --config "{\"parser_install_directories\":[\"${TMPDIR:-/tmp}\"]}"
npm ci
```

The corpus check parses every `.hirsel` and `.hdata` file under `core/`, every Hirsel fence
in the spec, `core/std/api/**/*.md`, and the gated guides (including the primer when present). It also reads the compiler's keyword
table in `compiler/hirsel-source/lex.hirsel`: the grammar must reserve
exactly the compiler's keywords, and every other fixed word must parse as an
identifier in each binding and identifier position. Existing syntax refusal markers
require an error on the marked line. Semantic refusals must parse cleanly.
The editor parser accepts function signatures because core and foreign
modules use them and Tree-sitter does not read package manifests.
