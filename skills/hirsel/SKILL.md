---
name: hirsel
description: Write, check, test and fix Hirsel programs with the installed hirsel binary. Use when editing .hirsel or hirsel.hdata files or fixing a Hirsel refusal.
---

# Hirsel

Read AGENTS.md and hirsel.hdata. Start a project with
`hirsel new app`, `hirsel new app --lib` or `hirsel new notes --place`.
Work from the package directory.

## Find one answer offline

- Start with `hirsel docs show index --brief` or `hirsel docs search borrow --limit 1`.
  Add `--json` to search for a `selector` to pass to `hirsel docs show`.
  Open one section with `hirsel docs show guide/primer#5-views-mut-and-take`.
  Browse `hirsel docs show traps --outline` or `hirsel docs show cookbook --brief`.
  Try `hirsel docs show list.push` for one signature, `hirsel docs show essentials#lists`
  for related calls or `hirsel docs dump samples --examples` for runnable packages.
- Before writing a helper, search installed modules and locked dependencies
  with `hirsel search json --local`. Read the exact signature with
  `hirsel inspect --std --module json --interface --filter "fn parse("`.
  Check modes, errors and limits. Read source with
  `hirsel inspect core.list.append_within --source`.
- If a package is missing, try `hirsel search decimal --registry` online and
  `hirsel info hirsel.ai/decimal@1`. Review the version, interface and authority
  before `hirsel add PACKAGE@VERSION`. If it reports `needs_allow`, review the
  capability path before using `--allow`. Check `hirsel audit` and
  `hirsel inspect ALIAS --interface`. Commit the manifest and lockfile together.

## Follow the signature

- Call `list.len(xs)`, never `xs.len()`. No imports. Core extensions such as
  `list.sort` use the bare module name. Give a literal or generic an expected
  type (`let xs: List[u64] = []`) or call a named generic as `f::[T](x)`.
- An unmarked list parameter reads a view. Finish reading before mutation.
  Write `list.push(mut xs, 1)` to change the caller's list. Use `take xs` to
  transfer ownership to a consuming parameter. Pass fresh values bare.
  Repeat `bytes` and `steps` at calls. Propagate a `Result` with `?` or match it.
  Supply a default with `x ?? d`; move an owned `x` with `take x ?? d`.
- Waiting is inferred. Require `fn() -> u64 nowait` for a callback that must
  never wait. `noalloc` separately forbids allocation. Reserve outside the
  function, then check `list.append_within(mut dst, src)`. On `false`, report
  full capacity. The destination is unchanged.
- Pass capabilities explicitly. Narrow a directory with `host.read_only(d)`.
  Check program grants separately from `tests.grants` and per-test overrides.
  Trace a grant with `hirsel inspect --why-grant Stdout`.

## Verify the change

1. Run `hirsel check --json`. Read rule IDs, spans and fixes in top-level
   `diagnostics`. Follow the matching `next` command, including `--shape` for
   the precise example. Try `hirsel explain OWN-7` and `hirsel fix --dry-run --json`.
   Review the edits, apply safe fixes with `hirsel fix`, then `hirsel fmt .`.
2. Run `hirsel test --list` and copy a full name. In a new app, try
   `hirsel test --exact local/app@1/tests/test_twice`. Check the selected
   test ran. For simulation add `--sim --seed 7`. Keep the failure's repro line.
3. Exercise the changed behavior with `hirsel run` or `hirsel dev` for a Place.
   For CPU costs, use `hirsel docs show guide/cookbook#find-the-hot-spot`.
   Look up one flag with `hirsel docs show command/test#exact`.
