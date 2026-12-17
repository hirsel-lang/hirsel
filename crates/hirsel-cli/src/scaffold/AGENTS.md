# Hirsel project

Hirsel is a new language—do not guess Rust, Zig, or Go syntax.

## Syntax and interfaces

- For unfamiliar syntax, run `hirsel explain primer` for your installed version.
- If you do not know a library name or signature, look it up with `hirsel inspect`.
  - `hirsel inspect --std --module <name> --interface` (or `--filter <text>`)
  - `hirsel inspect --core --interface`

## Edit and verify loop

1. Run `hirsel check --json`. Read rule IDs, spans, and `fixes` in top-level `diagnostics`. Run `hirsel fix` to apply `safe` fixes and recheck.
2. Read the exact rule with `hirsel explain <RULE>` (or `hirsel explain --list`); fix to the rule, not the message wording.
3. Format with `hirsel fmt .`, test with `hirsel test`, and run with `hirsel run` (pass `--grant KIND` / `--dir PATH` for capabilities).

## Find existing code

- Run `hirsel docs search "<topic>" --json` for installed rules, guides, and symbols. Use `hirsel docs show guide/primer` for the primer and `hirsel help <command> --json` for command options and schemas.
- Check core and std for text, collections, codecs, HTTP, cryptography, and simulation. Search the [package registry](https://pkg.hirsel.ai/) for other libraries. Run `hirsel add <package>@<version>` (passing `--allow KIND,...` after reviewing the consent card if it reaches authority), review authority with `hirsel audit`, and inspect the API with `hirsel inspect <alias> --interface`.

## Key language rules

- No imports, methods, or traits. Call modules by path (`list.push(mut xs, 1)`).
- Match `mut`, `take`, `bytes`, and `steps` modes at calls. Unmarked parameters can borrow for the call.
- Annotate literals or generic calls in `let` (`let n: u64 = 0`).
- Use `f::[T](x)` to pass explicit type arguments to a named generic function.
- A local can shadow an earlier binding. One parameter list or pattern needs distinct binding names.
- Pass capabilities as parameters. Mark ordinary functions that call waiting operations `waits`.
