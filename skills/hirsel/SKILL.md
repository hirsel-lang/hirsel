---
name: hirsel
description: Write, check, test and fix Hirsel programs with the installed hirsel binary. Use when editing .hirsel or hirsel.hdata files or fixing a Hirsel refusal.
---

# Hirsel

Read AGENTS.md and hirsel.hdata (new manifests use deterministic `("src/**/*.hirsel", "")` globs while `hirsel.lock` locks external dependencies; single-host Apps define `compose()` in `app.hirsel`). Start with `hirsel new app`, `hirsel new app --lib` or `hirsel new notes --place`. Work from the package directory.

## Find one answer offline

- Start with `hirsel docs show index --brief` or `hirsel docs search borrow --limit 1`.
  Add `--json` for a `selector` to pass to `hirsel docs show`.
  Open sections with `hirsel docs show guide/primer#5-views-mut-and-take`,
  `hirsel docs show traps --outline`, `hirsel docs show cookbook --brief`,
  `hirsel docs show list.push`, `hirsel docs show essentials#lists`,
  or `hirsel docs dump samples --examples` for runnable packages.
- Search installed modules and locked deps with `hirsel search json --local`.
  Read signatures with `hirsel inspect --std --module json --interface --filter "fn parse("`
  and source with `hirsel inspect core.list.append_within --source`.
- Online: `hirsel search decimal --registry` and `hirsel info hirsel.ai/decimal@1`.
  Review version, interface and authority before `hirsel add PACKAGE@VERSION`
  (check `needs_allow` witness paths before `--allow`). Run `hirsel audit` and
  `hirsel inspect ALIAS --interface`. Commit manifest and lockfile together.

## Follow the signature

- Call `list.len(xs)`, never `xs.len()`. No imports. Core extensions (`list.sort`)
  use the bare module name. Give literals/generics an expected type (`let xs: List[u64] = []`)
  or call `f::[T](x)`. Bounds include `readable` and `buildable` (16 total).
  Wrapping math uses `+%`, `-%`, `*%`.
- Unmarked list params read a view; finish reading before mutating.
  Write `mut xs` to mutate, `take xs` to move, bare for fresh values; repeat
  `bytes`/`steps` at calls. Propagate `Result` with `?`, default with `x ?? d`
  (`take x ?? d` for owned).
- Waiting is inferred; require `nowait` to forbid waiting, `nofail` to forbid
  failures, and `noalloc` to forbid allocation (reserve first, check
  `list.append_within(mut dst, src)`).
- Pass capabilities and `Secret[T]` explicitly (`HIRSEL_RECORD_MODE=sealed` with
  `HIRSEL_RECORD_KEY=PATH` for recording). Narrow dirs with `host.read_only(d)`. Check program grants separately
  from `tests.grants`. Trace with `hirsel inspect --why-grant Stdout`.

## Verify the change

1. Run `hirsel check --json` (read `diagnostics` and follow `next`, `hirsel explain OWN-7`,
   `hirsel fix --dry-run --json`, `hirsel fix`, `hirsel fmt .`). Use `hirsel merge`
   for syntax-aware 3-way merges.
2. Run `hirsel test --list` and `hirsel test --exact NAME`. Use `--sim --seed 7`
   or `hirsel sim` for `@sim`, and `hirsel prove` for `@rule`/`@prove`. Keep repro lines.
3. Run with `hirsel run`, `hirsel dev`, or `--gpu PLAN.json -o OUT` on `hirsel build`
   and `hirsel dev` for shaders. Profile via `hirsel docs show guide/cookbook#find-the-hot-spot`.
   Check flags via `hirsel docs show command/test#exact`.
