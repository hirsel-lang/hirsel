# Build with your coding agent

Give the agent one behavior to change and a way to see it work. Start in an
existing package or [install Hirsel](FIRST-DAY.md#install) and create one.

```sh
hirsel new hello
cd hello
hirsel test --list
hirsel test --exact local/app@1/tests/test_twice
```

## Give the agent a small task

Paste this into the agent working in `hello/`.

```text
Read AGENTS.md and hirsel.hdata. Add a public append function in main that
writes bytes to an existing buffer without allocating or waiting. Return
false and leave the buffer unchanged if the whole input cannot fit.
Find the existing core operation and show its signature before editing.
Test an exact fit and a rejected write with space left for only part of it.
Run the new test by its full name. Report what actually ran and any gaps.
```

The test belongs in `tests/tests.hirsel`. It calls `main.append` because
`hirsel.hdata` assigns the implementation and test to different modules (newly
scaffolded manifests use `("src/**/*.hirsel", "")` and `("tests/**/*.hirsel", "")`
globs pinned via `LockedSource` entries in `hirsel.lock`). Check the returned
boolean **and** the final bytes. A test that checks only the boolean would miss
a partial write.

## Look up the installed answer

The scaffold writes AGENTS.md. For an existing project, read the same
toolchain's [skill](../skills/hirsel/SKILL.md) with `hirsel docs show guide/skill`.
Find one recipe or operation offline.

```sh
hirsel docs search "append without allocating" --limit 3
hirsel docs show guide/cookbook --brief
hirsel docs show guide/cookbook#append-without-allocating
hirsel inspect --core --module list --interface --filter within
hirsel inspect core.list.append_within --source
```

For a small starting context, use `hirsel docs show traps --outline` for
common mistakes or `hirsel docs show essentials#lists` for a group of related
signatures. To check a flag, try `hirsel docs show command/test#exact`.
With `hirsel docs search --json "read a file"`, feed the first hit's `selector`
to `hirsel docs show`. Inspect the origin before trusting a dependency's text.

For a skill directory, run `hirsel docs dump ./hirsel --skill` in your agent's
skills folder. This creates only `hirsel/SKILL.md`. To browse the full reference
offline, run `hirsel docs dump ./hirsel-docs` and open `hirsel-docs/INDEX.md`.
Preview the runnable recipes with `hirsel docs show runnable --outline`.
For a working project, run `hirsel docs dump samples --examples`. Open
`samples/INDEX.md`, change into `samples/` and copy one exact command.
Start with `hirsel run recipes --offline`. To exercise a bounded write,
open `guide/runnable#bounded-append`. Change the test and repeat its
command. For a program, compare stdout and exit with the expected result.
The cleanup example deliberately fails.

Each export needs a new directory. The optional `hirsel explain --agent-bundle`
prints a much larger reference in one call.

For another task, search modules and locked packages with
`hirsel search json --local`. Read the exact declaration with
`hirsel inspect --std --module json --interface --filter "fn parse("`.
If no local implementation fits, try `hirsel search decimal --registry`
online and inspect a release with `hirsel info hirsel.ai/decimal@1`.
Review its version, content root, interface and authority before adding it.
If `hirsel add` reports `needs_allow`, review the witness path before
allowing a capability. See [Auditing package authority](packages.md#auditing-package-authority).

## Check the edit

Read rule IDs, spans and fixes in the top-level `diagnostics` from
`hirsel check --json`. Use `hirsel docs search OWN-7` for related examples
and `hirsel help fix --json` for the installed command contract.

### Preview a repair

Ask the agent to run `hirsel fix --dry-run --json` before editing. For example, `hirsel explain OWN-7` explains why this call needs a mode at the call site.

```hirsel
pub fn edit(mut xs: List[u64]) { list.clear(xs) } // refused: OWN-7
```

The plan and the editor's quick fix both insert `mut ` immediately before the argument. Check that the caller intends to clear the list, then accept the quick fix or run `hirsel fix`.

```hirsel
pub fn edit(mut xs: List[u64]) { list.clear(mut xs) }
```

Run `hirsel check` and preview again. This time there should be no edit. For contrast, consider this incomplete match (`LANG-17`).

```hirsel
pub fn missing(b: bool) -> u64 { match b { true => 1u64 } } // refused: LANG-17
```

The editor can suggest a placeholder for the missing arm. The default plan skips it. Tell the agent what `false` should return and test that case.

## Check the result

Run `hirsel fmt --check .` and `hirsel test --list`. Copy the new test's full
name into `hirsel test --exact NAME --json`. Check the definition, status and
source in `result.tests`. A cached result records an earlier execution.
For simulation and proof checks, run `hirsel sim` (`@sim`) and `hirsel prove`
(`@prove`), keeping the printed repro command and seed on any simulated failure.
Use `hirsel merge` for syntax-aware three-way merges, and `hirsel build --gpu`
or `hirsel dev --gpu` when working on shader modules. See
[Testing](COOKBOOK.md#9-testing) and [Reading a simulation failure](testing-and-simulation.md#reading-a-simulation-failure).

For changes to public functions or dependencies, compare against the
pre-edit Git revision with `hirsel audit --since BASE`. Review the affected
callers, tests and capability paths, including `Secret[T]` grants (`HIRSEL_RECORD_MODE=sealed`
when recording). Check the directory and host scopes in launch grants too. They
can change while the capability kind stays the same.

## Try a Place

Create a separate project for one of these tasks (`compose()` in `app.hirsel` declares the single-host App).

```sh
hirsel new notes --place
cd notes
hirsel test --all
hirsel dev
```

Open the printed public HTTP address. In a second terminal in `notes/`, run
`hirsel dev token` to sign in. See [Places](PLACES.md) for the starter.

### Notes with a power-cut test

> Extend the starter Notes Place with a caller-scoped request key. Write the note and its receipt in one Store transaction. Add a seeded `std.sim.fs` test that cuts power during the write and reopens the same Store. After recovery, retry the same request and assert there is one note and one receipt with the same note ID. Cover a durable commit whose reply was lost and a write interrupted before commit. Print the seed if an assertion fails.

See [Saving while the disk is full](testing-and-simulation.md#example-saving-while-the-disk-is-full)
for a simulated filesystem.

### Live board

> Build a shared checklist in one Place. Toggle an item in a Store transaction
> and subscribe to the board query with the generated browser SDK. Open two
> tabs. Change one item in the first tab and check the second updates without
> a reload. Test that the subscribed query reflects the committed toggle.

See [Follow a write into the live view](PLACES.md#follow-a-write-into-the-live-view).

### Rate-limited webhook worker

> Accept a webhook event ID and enqueue work in a Store transaction. Deduplicate deliveries by event ID. Drain the queue at a fixed rate with an explicit clock and a bounded batch size. Test duplicate delivery, exhausted quota, and resumption after time advances. Use simulated time and a fake receiver. If you add outbound delivery, give the receiver an idempotency key and test the lost-reply case.

See [A test with a simulated clock](COOKBOOK.md#a-test-with-a-simulated-clock).
