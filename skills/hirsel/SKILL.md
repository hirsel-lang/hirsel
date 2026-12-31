---
name: hirsel
description: Write, check, test and fix Hirsel programs with the installed hirsel binary. Use when editing .hirsel or hirsel.hdata files or fixing a Hirsel refusal.
---

# Hirsel

Start with `hirsel explain index`: the task map names the guide, library and
command for each common job. Read the primer for your installed version with
`hirsel explain primer`. Use `hirsel help <command> --json` for the installed
command's options and contract.

## Find existing code

1. Run `hirsel docs search "<topic>" --json` to find guides, rules, and symbols.
   Open a result with `hirsel docs show <ID>` or `<ID>#<anchor>`. Without the
   installed docs bundle, use `hirsel explain` and `hirsel inspect`.
2. Run `hirsel inspect --core --interface` or
   `hirsel inspect --std --interface --filter <text>` for actual signatures.
   Check the libraries for text, collections, codecs, HTTP, cryptography, and
   simulation before writing helpers.
3. Find registry packages with `hirsel search <query> --registry` and read one
   with `hirsel info <package>`. Select a release with
   `hirsel add <package>@<version>`, review authority with `hirsel audit`, and
   inspect with `hirsel inspect <alias> --interface`.

## Edit and verify

1. Start a package with `hirsel new app` or `hirsel new app --lib`. Use
   `min_hirsel: "0.6.0"` or later for package encoding 7.
2. Run `hirsel check --json`. Its v2 envelope has top-level `diagnostics` with
   rule IDs, spans, available line and column details, and applicable `fixes`.
   Use `hirsel explain OWN-7` for a rule and `hirsel fix` to apply safe fixes
   and recheck. Review optional edits before using `--maybe` or `--placeholder`.
3. Run `hirsel fmt .` and `hirsel test --all`. Use `hirsel eval <expr>` for a pure
   expression, `hirsel run` for a program, `hirsel dev` for a Place or App, or
   `hirsel inspect app.hirsel --json` to inspect an App composition without
   launching programs.
   Supply program grants in `hirsel.hdata` or with `--grant KIND` and `--dir PATH`.
   Tests receive grants from `tests.grants` and any per-test override.

## Language essentials

- Write full top-level signatures. Call modules by path, such as
  `list.push(mut xs, 1)` or `std.json.parse(...)`. Std extensions of core
  modules use the bare core name, as in `string.trim(s)`.
- Give an unsuffixed literal or open generic an expected type
  (`let n: u64 = 0`, `let xs: List[u64] = list.new()`). Write `f::[T](x)`
  for explicit type arguments on a named generic function.
- A local may shadow an earlier binding. Its initializer reads the previous
  binding. Names within one parameter list or pattern must be distinct.
- Repeat `mut`, `bytes`, and `steps` where the signature requires them. Use
  `take` to move from a place to a consuming parameter. An unmarked parameter
  can borrow for the call. Use `scoped[view] fn` for callbacks that admit
  only view captures from a scoped closure.
- Handle a `Result` with a binding, match, or `?`. Use `let _ = e` for
  deliberate discard. Pass capabilities as parameters. The compiler infers
  suspension through calls. A plain callback may wait. Require `nowait` after its
  result when it must never wait.

For worked examples, read `hirsel explain cookbook`.
