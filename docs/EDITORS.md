# Editor setup

Install Hirsel and run `hirsel --version` to check that the executable is on
PATH. `hirsel lsp` serves the Language Server Protocol over standard input and
output. Editor clients start the command when you open a Hirsel file.

## VS Code and Cursor

[Build from source](https://github.com/hirsel-lang/editors/tree/main/vscode#build-from-source)

In VS Code, look for the extension ID `hirsel.hirsel` in the Extensions view.
Cursor users can look for the same ID in Open VSX.
[VS Code Marketplace](https://marketplace.visualstudio.com/items?itemName=hirsel.hirsel) ·
[Open VSX](https://open-vsx.org/extension/hirsel/hirsel)

To install a release directly, download `hirsel-VERSION.vsix` from the Assets
section of an `editor-vVERSION` release. In either editor, run **Extensions:
Install from VSIX...** from the command palette and select the file.
[GitHub Releases](https://github.com/hirsel-lang/hirsel/releases)

Open a `.hirsel` or `.hdata` file in a workspace. `hirsel lsp` provides semantic
diagnostics, hover, go-to-definition, references, rename, semantic tokens, inlay
hints, code actions, and `.hdata` schema validation for workspace members; for an
unowned file such as a root `app.hirsel`, it reports syntax diagnostics only. Use
`hirsel inspect app.hirsel --json` on the command line for the checked App
composition plan. The Hirsel status bar item shows the language
server state. Click it to open the Hirsel output channel. The extension searches
PATH, `~/.local/bin`, `~/.cargo/bin`, then `~/.hirsel/bin` on Linux and macOS.
To select a specific executable, set
`hirsel.executable` to its absolute path in your user settings.

A client may send `{"shadowedArms": true}` as `initializationOptions` to have the
server warn about match arms that can never run. The server warns about an arm
when an earlier unguarded arm has the same variant with only names or `_` inside
it, or when an earlier unguarded arm is `_`. The warning points at both arms. It
stays silent for guarded arms, ranges and literals compared with each other, and
constructors that may have no values, such as `Error` on `Result[T, Never]` or a
payload of a type parameter. It also stays silent in a definition with a refusal.
The option is off by default and never changes what `hirsel check` accepts or
reports.

## Neovim

Use Neovim 0.11 or later. From a clone of
[hirsel-lang/editors](https://github.com/hirsel-lang/editors), build the
Tree-sitter parsers with Git, Python 3.11 or later and a C compiler.

```sh
nvim/scripts/install-parser.sh
```

In `init.lua`, add the adapter to your runtime path and enable the server.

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

Open a `.hirsel` or `.hdata` file under the project's `hirsel.hdata`.
The adapter also documents format on save.
[Neovim adapter](https://github.com/hirsel-lang/editors/tree/main/nvim)

## Zed

Install Rust with rustup and make `hirsel` available on Zed's PATH. In Zed, run
**zed: install dev extension** from the command palette and select the `zed` directory
in a clone of [hirsel-lang/editors](https://github.com/hirsel-lang/editors).
Zed builds the extension and fetches the pinned Tree-sitter parsers. Open a
`.hirsel` or `.hdata` file to start the server.
[Zed adapter](https://github.com/hirsel-lang/editors/tree/main/zed)

## Semantic merge check

After a merge, an editor can ask the language server what a textual merge can not see. The
check runs even when Git merged cleanly. Send the custom request `hirsel/merge` with
`textDocument` (any file of the merged project), the `base`, `left` and `right` directories
(relative to the project, or absolute inside the workspace; check them out with
`git worktree add`) and an optional `apply` Boolean. The open project, including unsaved
buffers, is the merged result.

The reply's `report` lists conflicts. Each one names its sites, the binding each side intended
and the binding the merge produced. It covers:

- a reference captured by a local the other side renamed or added;
- a definition one side deleted and the other edited;
- competing renames or moves;
- changed signatures, authority and contracts;
- merged code that no longer checks;
- text from neither parent.

Calls into a definition the other side changed only in its body are listed as `interactions`.
`checker_reuse` measures checker work only. The report never claims that two definitions behave
the same because their hashes match.

When every conflict has one mechanical repair, the server checks the repaired tree in
isolation. The intended bindings must hold, authority must not change, no new conflict may
appear, and the tests that reach a changed definition must pass. Repaired text that comes from
neither parent widens this to every test. The request only previews the repair. With
`apply: true`, a validated repair comes back as `edit`, a versioned workspace edit the editor
applies. The edit is withheld when a file changed since it was read, or when the repair is
generated, ambiguous, failed or cancelled. `$/cancelRequest` stops the check.
