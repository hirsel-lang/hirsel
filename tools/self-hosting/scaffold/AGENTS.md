# Hirsel project

Hirsel is a new language—do not guess Rust, Zig, or Go syntax.

## Where to find things

- Start with `hirsel explain index`: the task map names the guide, library and command for each common job (Store, Places, durable work, HTTP, testing, hot reload, profiling, deploy).
- For unfamiliar syntax, run `hirsel explain primer` for your installed version.
- Search installed guides, rules, and symbols with `hirsel docs search "<topic>" --json`; open a hit with `hirsel docs show <ID>`. Use `hirsel help <command> --json` for command options and schemas.
- Without the docs bundle, use `hirsel explain first-day` and `hirsel explain cookbook` for examples. If you do not know a library name or signature, look it up with `hirsel inspect`.
  - `hirsel inspect --std --module <name> --interface` (or `--filter <text>`)
  - `hirsel inspect --core --interface`
- Search the registry with `hirsel search <query> --registry` and read a card with `hirsel info <package>`. Run `hirsel add <package>@<version>` (passing `--allow KIND,...` after reviewing the consent card if it reaches authority), review authority with `hirsel audit`, and inspect the API with `hirsel inspect <alias> --interface`.

## Edit and verify loop

1. Run `hirsel check --json`. Read rule IDs, spans, and `fixes` in top-level `diagnostics`. Run `hirsel fix` to apply `safe` fixes and recheck.
2. Read the exact rule with `hirsel explain <RULE>` (or `hirsel explain --list`); fix to the rule, not the message wording.
3. Format with `hirsel fmt .`, test with `hirsel test`, and use `hirsel run` for a program or `hirsel dev` for a Place. Use `--dir PATH` for directories and a scoped rule such as `--grant 'Net=Listen 127.0.0.1/32 8080-8080'` for a listener.

## Key language rules

- No imports, methods, or traits. Call modules by path (`list.push(mut xs, 1)`).
- Match `mut`, `take`, `bytes`, and `steps` modes at calls. Unmarked parameters can borrow for the call.
- Annotate literals or generic calls in `let` (`let n: u64 = 0`).
- Use `f::[T](x)` to pass explicit type arguments to a named generic function.
- A local can shadow an earlier binding. One parameter list or pattern needs distinct binding names.
- Pass capabilities as parameters. Mark ordinary functions that call waiting operations `waits`.
