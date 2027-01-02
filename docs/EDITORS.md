# Editor setup

Install Hirsel and run `hirsel version` to verify that the executable is on `PATH`. `hirsel lsp` serves the Language Server Protocol over standard input and output; editor clients start it when you open a Hirsel file.

## VS Code and Cursor

1. In VS Code, search for `hirsel.hirsel` in the Extensions view ([VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=hirsel.hirsel)). In Cursor, install the same ID from [Open VSX](https://open-vsx.org/extension/hirsel/hirsel).
2. To install a release offline, download `hirsel-VERSION.vsix` from the Assets section of an `editor-vVERSION` release on [GitHub Releases](https://github.com/hirsel-lang/hirsel/releases), then run **Extensions: Install from VSIX...** from the command palette.
3. To build the extension locally instead, follow [Build from source](https://github.com/hirsel-lang/editors/tree/main/vscode#build-from-source).

Open a `.hirsel` (including `app.hirsel`) or `.hdata` file in a workspace. `hirsel lsp` provides diagnostics, hover, completion, signature help, go-to-definition, references, document symbols and highlights, rename, semantic tokens, inlay hints, formatting, code actions, and `.hdata` schema validation for workspace members. Workspace discovery reads up to 4,096 `.hirsel` and `hirsel.hdata` files per member (at most 16 MiB per file); when a member crosses that limit or has an unreadable directory or source file, `hirsel lsp` marks the workspace partial via a `workspace_partial` warning diagnostic and a `window/showMessage` warning, returns request errors (`-32803`) when an unresolved definition or reference query cannot distinguish a missing symbol from an omitted file, and refuses workspace renames and merges until discovery is complete. `hirsel lsp` checks `app.hirsel` as a pure composition unit without running project setup or launching processes; run `hirsel inspect app.hirsel --json` for the same checked App plan on the command line. A standalone `.hirsel` file with no enclosing `hirsel.hdata` is checked against `std` on its own.

The Hirsel status bar item shows the language server state; click it to open the Hirsel output channel. The extension searches `PATH`, `~/.local/bin`, then `~/.hirsel/bin` on Linux and macOS. To select a specific executable, set `hirsel.executable` to its absolute path in your user settings.

## Inspect ownership

From a package directory, ask about one function or a position inside its body.

```sh
hirsel inspect --ownership run
hirsel inspect --ownership main.hirsel:4:5 --json
```

The function name must be unique in the package. CLI lines and Unicode character
columns start at 1. Put the cursor on the operation, for example on `list.push`
in a function that still reads a view of the list. The report names the holder,
the place it views and the later read that keeps it borrowed. A loan with no
later read at the operation is reported as such.

An editor can send the custom LSP request `hirsel/ownership` for an open document.
Positions use the negotiated encoding and start at 0. Supply `textDocument.version`
to reject a request sent for an older revision (the server returns JSON-RPC error
`-32801` `"Content modified"` on a version mismatch). While workspace changes are
pending, the server returns an unknown result (`"Workspace changes are pending."`).

```json
{"textDocument":{"uri":"file:///project/main.hirsel","version":7},"position":{"line":3,"character":4}}
```

The LSP result and the CLI JSON `result` have the same fields. Read `text` for
display or use `steps` for slot states, move sites and loans. A `point` shows
the state entering an expression. A `wait` shows the state after passing the
arguments of a waiting call. Loan witnesses refer to the continuation of the
operation. `cleanup` lists named owners in release order, including pending
cleanup at the point, scope exits, returns, loop exits, propagation through
`?` and call unwinding where available. A moved slot is skipped. A conditional
drop depends on which branch ran. Compiler temporaries are omitted.

Check `status` and `unknown` before using the result. A rejected body can
still show the checker’s observations up to the refusal. Incomplete checks
and unavailable lowering give `cleanup: null`. A stale document cannot supply
an earlier cleanup plan. The query never changes the source or a lifetime.

## Neovim

Use Neovim 0.11 or later. From a clone of [hirsel-lang/editors](https://github.com/hirsel-lang/editors), build the Tree-sitter parsers with Git, Python 3.11 or later, and a C compiler:

```sh
nvim/scripts/install-parser.sh
```

In `init.lua`, add the adapter to your runtime path and enable the server:

```lua
vim.opt.runtimepath:prepend("/path/to/editors/nvim")
vim.api.nvim_create_autocmd("FileType", {
  pattern = { "hirsel", "hirsel_data" },
  callback = function(args)
    vim.treesitter.start(args.buf)
  end,
})
vim.lsp.enable("hirsel")
```

Open a `.hirsel` or `.hdata` file under the project's `hirsel.hdata`. Run `:checkhealth vim.lsp` (or hover a symbol with `K`) to confirm `hirsel` is attached to the buffer. The [Neovim adapter](https://github.com/hirsel-lang/editors/tree/main/nvim) also documents format on save.

## Zed

Install Rust with rustup (required only to build the Zed dev extension itself, not Hirsel) and make `hirsel` available on Zed's `PATH`. In Zed, run **zed: install dev extension** from the command palette and select the `zed` directory in a clone of [hirsel-lang/editors](https://github.com/hirsel-lang/editors). Zed builds the extension and fetches the pinned Tree-sitter parsers.

Open a `.hirsel` or `.hdata` file to start the server, and hover a symbol or check the status bar language server indicator to confirm `hirsel` is running. See the [Zed adapter](https://github.com/hirsel-lang/editors/tree/main/zed) for details.

## LSP client options and custom requests

The sections below document `hirsel lsp` protocol options for editor integrations. For command-line semantic merge checks without an LSP client, run `hirsel merge BASE LEFT RIGHT [MERGED] [--apply] [--json]`.

### Expression evaluation (`hirsel/eval`)

An editor can send the custom LSP request `hirsel/eval` to evaluate a constant or
pure Hirsel expression in the context of an open document:

- `textDocument`: `{ "uri": "..." }` identifying the open document;
- `expression` (string) **or** `range` (`{ "start": ..., "end": ... }` using the negotiated position encoding) selecting the expression text.

Missing or invalid `textDocument.uri` or an empty `expression`/`range` returns
JSON-RPC error `-32602`. Otherwise the reply reports either a `"complete"` result
with the evaluated value and JSON representation, or a refusal when the expression
cannot be evaluated in the editor.

### Shadowed match arms (`shadowedArms`)

A client may send `{"shadowedArms": true}` in `initializationOptions` to have the server warn about match arms that can never run. The server warns about an arm when an earlier unguarded arm has the same variant with only names or `_` inside it, or when an earlier unguarded arm is `_`. The warning points at both arms.

It stays silent for guarded arms, ranges and literals compared with each other, constructors that may have no values (such as `Error` on `Result[T, Never]`), and all generic functions. It also stays silent in a definition with a refusal. The option is off by default and never changes what `hirsel check` accepts or reports.

### Semantic merge check (`hirsel/merge`)

After a merge, an editor client can ask `hirsel lsp` what a textual merge cannot see, even when Git merged cleanly. Send the custom request `hirsel/merge` with:

- `textDocument`: any file of the merged project;
- `base`, `left`, and `right`: directory paths for the base and both parents (relative to the project or absolute inside the workspace; check them out with `git worktree add`);
- `apply` (optional boolean): request a validated workspace edit instead of a preview only.

The open project, including unsaved buffers, is treated as the merged result.

For a read-only comparison without a checkout, send `params.snapshots` in place of
the editor arguments. Supply all four objects. `base` maps workspace-relative
paths to UTF-8 text including manifests, lock files and sources. `left`,
`right` and `merged` each independently overlay **base**. Omit a path to
inherit it, supply text to add or replace it, or use `null` to remove it.
For example, the following parameters compare a deletion with an unchanged
parent, assuming `base` also contains the project's manifests and other files.

```json
{"snapshots":{"base":{"unused.hirsel":"fn unused() {}\n"},"left":{"unused.hirsel":null},"right":{},"merged":{"unused.hirsel":null}}}
```

Snapshot requests reject `apply` and `textDocument`. They use no open buffers
or project files from disk. Normal manifest and published dependency checks
still apply. Each snapshot is limited to 4,096 files and 16 MiB per file,
with a 64 MiB limit on the complete LSP message. The checker can reuse work
from the base for the parents and from the left parent for the merged result.
The response describes the supplied merged tree. A proposed repair is a
preview and never changes the supplied sources.

The reply's `report` lists semantic conflicts. Each conflict names its sites, the binding each side intended, and the binding the merge produced:

- a reference captured by a local the other side renamed or added;
- a definition one side deleted and the other edited;
- competing renames or moves;
- changed signatures, authority, and contracts;
- merged code that no longer checks;
- text from neither parent.

Calls into a definition the other side changed only in its body are listed as `interactions`. `checker_reuse` measures checker work only; the report never claims that two definitions behave the same because their hashes match.

When every conflict has one mechanical repair, the server checks the repaired tree in isolation: intended bindings must hold, authority must not change, no new conflict may appear, and tests reaching a changed definition must pass (repaired text from neither parent widens validation to every test). Without `apply: true`, the request only previews the repair. With `apply: true`, a validated repair returns `edit`, a versioned workspace edit the editor applies. The server withholds `edit` when a file changed since it was read, when a target file is marked `@generated` or `DO NOT EDIT`, or when the repair is ambiguous, fails validation, or is cancelled. `$/cancelRequest` stops the check.
