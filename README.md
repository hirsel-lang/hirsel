<p align="center">
  <a href="https://hirsel.ai"><img src="docs/assets/banner.png" alt="Hirsel" width="720"></a>
</p>

Hirsel compiles to native code with no garbage collector, no lifetime annotations, and no ambient authority: every file, socket, and clock enters as an explicit parameter. Each service — a Place — keeps its typed ACID tables and live queries in one binary that runs locally or across a self-hosted Fleet.

[Install](#install) · [Why Hirsel](docs/WHY.md) · [Status](docs/STATUS.md) · [Primer](docs/PRIMER.md) · [Cookbook](docs/COOKBOOK.md) · [Docs](docs/index.md) · [Spec](docs/spec/index.md)

## Install

```sh
curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/v0.5.2-pre/install.sh | env HIRSEL_VERSION=v0.5.2-pre sh
```

Hirsel is in pre-release. `v0.5.2-pre` targets Linux x86-64 (`x86-64-v2` baseline) and ARM64 with glibc 2.28 or later; musl is unsupported, and the installer verifies the release signature by default. On Apple Silicon with macOS 26 or later, use the [`v0.4.2-pre` installer](https://github.com/hirsel-lang/hirsel/releases/tag/v0.4.2-pre) for the standalone workflow; on Windows 11, see [Ubuntu on WSL2](docs/FAQ.md#ubuntu-on-wsl2).

Open a new terminal and run a standalone project:

```sh
hirsel new hello && cd hello
hirsel check && hirsel test --all && hirsel run
```

Start a local Place with its declared browser SDK.

```sh
cd .. && hirsel new notes --place && cd notes
hirsel dev
```

Open the printed address over HTTP. In another terminal in `notes`, run `hirsel dev token` and paste the result into the sign-in form.

Create a library with `hirsel new example.com/mylib --lib`. Follow [First day with Hirsel](docs/FIRST-DAY.md) to add a library, develop a Place, and deploy with `hirsel deploy .` ([CLI spec](docs/spec/cli.md)). On `main` (upcoming `v0.6.0-pre`), multi-member composition and deployment policy live in `app.hirsel` rather than `hirsel.hdata`, and package encoding 7 requires `min_hirsel: "0.6.0"`.

- **Native and deterministic.** The compiler emits native code for development and release and always applies its optimizations; compute kits can also target Wasm32. Checked Hirsel has no undefined behavior and no data races, provided native foreign code honors its contract. [Benchmarks](#benchmarks) · [Foreign code](docs/spec/foreign.md)
- **Explicit authority and budgets.** Capabilities enter through parameters and grants, byte and step budgets bound execution, and `hirsel audit` reports what each dependency can reach. [Capabilities](docs/spec/capabilities.md) · [Budgets](docs/spec/budgets.md) · [Audit](docs/spec/cli-tools.md#auditing-dependencies)
- **Simulation and proofs.** Test crash recovery under deterministic simulation. Lean 4 proves properties of the CoreIR ownership model, and TLA+ models check Store, Runner, and Fleet protocol invariants. [Replay](docs/recording.md) · [Proofs and models](proofs/)
- **Built for humans and agents.** Complete signatures let both read a function on its own. Read the language primer offline with `hirsel docs show guide/primer`. [Signatures](docs/spec/language.md#lang-8-signatures) · [Agent tools](#for-agents)

## From one binary to a Fleet

A Place is a durable service written in ordinary Hirsel: typed tables, transactions, and live queries kept in a local directory by one native process. Build and test it locally, then run it on any Linux host you control or across a Fleet with no separate database or managed cloud service.

### Standalone CLI

This program counts the files below the current directory and their bytes on disk.

```hirsel run
// Counts the files below the current directory and their bytes on disk.
const FAILED: Exit = Exit(status: 1u8)

pub fn main(out: Stdout, here: Dir) -> Result[(), Exit] waits {
    let mut walk = std.dir.walk(here, None)
    let mut files = 0u64
    let mut size = 0u64
    while let Some(entry) = std.dir.next(mut walk) ?=> |_| FAILED {
        if let File = entry.kind {
            files += 1u64
            size += (host.stat(here, entry.name) ?=> |_| FAILED).size
        }
    }
    Ok(stdout.write(out, "\(files) files, \(size) bytes\n") ?=> |_| FAILED)
}
```

`hirsel build --release` compiles a native executable. Optimizations are always on; `--release` selects a separate cache identity and omits the frame of a leaf that cannot fail, calls nothing, and uses no stack. This program can reach only the `Stdout` and `Dir` granted in `hirsel.hdata`.

For repeatable tests, use [deterministic simulation](docs/testing-and-simulation.md). On Linux x86-64, [record a supported run](docs/recording.md#recording-builds) with `hirsel run PACKAGE --record PATH` and replay it without program grants via `hirsel tape replay PATH`.

### Durable Place

A typed table, a transaction through `store.Tx`, and a live query.

```hirsel
type Note: codec + send {
    text: String,
    until_ms: u64,
}

pub type Notes = store.Table[u32, Note]

pub fn save(mut tx: store.Tx, notes: Notes, _who: runner.Caller, take note: (u32, Note)) -> Result[
    (), String] {
    Ok(store.put(mut tx, notes, note.0, note.1) ?=> |_| "could not save the note")
}

fn all_notes(_tx: store.Tx, notes: Notes, take _input: ()) -> Result[runner.Answer[()], Capacity] {
    runner.table_answer("notes", notes, Unbounded, Unbounded)
}

pub fn place(mut reg: runner.Registry[(), Notes]) -> Result[(), runner.RegisterError] {
    runner.transact_recovered(mut reg, code.describe(save), 65536u64, runner.DEFAULT_STEPS)?
    let slots = runner.table_slot("notes", code.describe(notes_table))?
    runner.query(mut reg, code.describe(all_notes), take slots, 1048576u64, runner.DEFAULT_STEPS)
}

fn notes_table(notes: Notes) -> Notes {
    clone(notes)
}
```

A deterministic test that saves a note, survives a simulated power cut, and watches it expire:

```hirsel
@test
fn a_note_survives_a_power_cut_then_expires(tasks: Tasks) -> Result[(), store.Error] waits {
    let (time, take control) = provide.clock(0u64, 1000u64)
    let mut hand = take control
    let (d, disk) = mount(tasks, time, std.sim.fs.new())
    save_and_sync(tasks, d, time, Note(text: "buy milk", until_ms: 61000u64))?
    let (root, _server) = mount(tasks, time, power_cut(take d, take disk, 42u64))
    let (take db, notes) = open(tasks, root, time, Open)?
    let mut after = take db
    assert(text(after, notes)? == Some("buy milk"))
    clock.set_wall(mut hand, 61000u64)
    let swept = store.sweep_expired(mut after, store.Limits(rows: 10u64, byte_limit: 65536u64, postings: 4096u64))?
    assert(swept.rows == 1u64)
    assert(text(after, notes)? == None)
    store.close(take after)
}
```

<details>
<summary>Test harness (schema, simulated disk mount, and power cut)</summary>

```hirsel
fn expires(_id: u32, note: Note) -> Option[u64] {
    Some(note.until_ms)
}

pub fn schema(mut d: store.Declare) -> Result[Notes, store.Error] {
    let mut notes: store.TableDecl[u32, Note] = store.declare_table(mut d, "notes")?
    store.expire_rows(mut d, mut notes, code.describe(expires))?
    store.finish(mut d, take notes)
}

fn open(tasks: Tasks, d: Dir, time: Clock, mode: store.Mode) -> Result[(store.Db, Notes),
    store.Error] waits {
    let options = store.writer_opening(Directory, 67108864u64, store.default_settings())
    let mut db = store.open(tasks, d, time, provide.random(7u64), options)?
    let notes = store.bind_declaration(mut db, mode, schema)?
    Ok((take db, notes))
}

// Saves a note as note 1 and waits until the commit is on disk.
fn save_and_sync(tasks: Tasks, d: Dir, time: Clock, take note: Note) -> Result[(),
    store.Error] waits {
    let (take opened, notes) = open(tasks, d, time, Migrate)?
    let mut db = take opened
    let saved = store.run(mut db, None, (notes, take note), fn(mut tx, env) -> Result[(),
        store.Error] {
        let local = store.Caller(issuer: 2u8, subject: b"local")
        Ok(result.unwrap(save(mut tx, env.0, local, (1u32, clone(env.1)))))
    })?
    let Committed(done) = saved else {
        fail("the save did not commit")
    }
    store.durable(mut db, done.ticket)?
    drop(take db)
    Ok(())
}

fn text(db: store.Db, notes: Notes) -> Result[Option[String], store.Error] waits {
    match store.get(store.reader(db)?, store.snapshot(db), notes, 1u32)? {
        Some(note) => Ok(Some(clone(note.text))),
        None => Ok(None),
    }
}

type Mount: send {
    image: std.sim.fs.Fs,
    clock: Clock,
    ready: Sender[Dir],
}

fn serve(take served: Mount) -> std.sim.fs.Fs waits {
    let Mount(image: take saved, clock, ready: take ready) = take served
    let (d, port) = provide.dir(bytes 131072u64)
    let _ = channel.try_send(ready, d)
    drop(take ready)
    let mut image = take saved
    let mut plan = std.sim.world.plan(1u64)
    std.sim.fs.serve(mut image, mut plan, clock, take port)
    take image
}

fn mount(tasks: Tasks, clock: Clock, take image: std.sim.fs.Fs) -> (Dir, Task[
    std.sim.fs.Fs]) waits {
    let (ready, wait_ready): (Sender[Dir], Receiver[Dir]) = channel.new(1u64)
    let server = task.spawn(tasks, bytes 16777216u64,
        Mount(image: take image, clock: clock, ready: take ready), serve)
    (result.unwrap(channel.receive(wait_ready)), take server)
}

// Unmounts the disk and cuts its power: only synced writes, and a seeded
// prefix of the rest, survive.
fn power_cut(take d: Dir, take server: Task[std.sim.fs.Fs], seed: u64) -> std.sim.fs.Fs waits {
    drop(take d)
    let mut image = result.unwrap(task.join(take server))
    let mut plan = std.sim.world.plan(seed)
    std.sim.fs.crash(mut image, mut plan)
    take image
}
```

</details>

The test saves a note and waits until it is on disk, cuts power to a simulated disk at a seeded point, reopens the Store, then advances the simulated clock past the note's expiry. With this build and these limits, the test repeats the same simulated disk failure for a given seed.

### Know what a dependency can reach

`hirsel audit` reports the authority each non-toolchain dependency carries and reaches. For `hirsel.ai/decimal@1.0.3`, no export carries a capability (`carried authority` has no rows beneath it) and every export's `reached kinds` list is empty, so the verdict is `pure`:

```text
hirsel.ai/decimal@1 1.0.3 (registry)
  carried authority
  reached kinds
    decimal/Fixed: []
  verdict: pure
```

### The Verification Loop

1. `hirsel check`: types, ownership, and capabilities, checked before anything runs.
2. `hirsel audit`: the authority each locked non-toolchain dependency can reach.
3. `hirsel test --all`: deterministic simulation, with a seeded power cut and a clock that moves only when the test moves it.
4. `hirsel build`: a native executable for the selected target. To host a Place, install a compatible host with `sudo hirsel up` and follow [Deploy a Place](docs/DEPLOY.md) for its operator context and plan.

### Publish a library

Give the package a scoped name in `hirsel.hdata`, such as `github.com/acme/json`, enroll the scope with `hirsel registry enroll`, and run `hirsel publish --json` (or `--dry-run` to preview the plan before signing). See [Packages and registry](docs/packages.md) and the [CLI contract](docs/spec/cli.md#agent-contract) for enrollment, recovery files, and verified release receipts.

## Editor setup

The editor starts `hirsel lsp` over standard input and output. See the [editor setup guide](docs/EDITORS.md) to install Hirsel support in VS Code, Cursor, Neovim, or Zed.

## What's included

- [std](core/std/API-INDEX.md) provides files, HTTP, JSON, codecs, crypto, simulation, and property testing.
- [Store](core/programs/store/STORE-SPEC.md) provides an embedded B+tree database with typed tables, secondary and spatial indexes, TTLs, snapshots, S3-backed archival, and point-in-time restore.
- [Runner](core/programs/runner/RUNNER-SPEC.md) serves durable calls, live query diffs, Rooms, and scheduled jobs.
- [Platform](core/programs/platform/) hosts Places and manages cutovers and recovery.
- [Fleet](docs/spec/fleet.md) deploys Places across hosts and cuts over to new builds. [Compute](core/programs/compute/) dispatches tasks to remote workers.

Generate self-contained TypeScript and Swift client SDKs ([SDK spec](docs/spec/sdk.md)), or pair the generated SDK with [React](https://github.com/hirsel-lang/react) or [Svelte](https://github.com/hirsel-lang/svelte). Places can also serve [HTML](https://github.com/hirsel-lang/html) with [Datastar](https://github.com/hirsel-lang/datastar) SSE.

Libraries at [github.com/hirsel-lang](https://github.com/hirsel-lang) include:

- Networking and media. [h2](https://github.com/hirsel-lang/h2), [h3](https://github.com/hirsel-lang/h3), [QUIC](https://github.com/hirsel-lang/quic), [gRPC](https://github.com/hirsel-lang/grpc), [codecs](https://github.com/hirsel-lang/codecs), [real-time protocols](https://github.com/hirsel-lang/realtime), and [ACME](https://github.com/hirsel-lang/certs).
- Data and storage. [PostgreSQL](https://github.com/hirsel-lang/postgres), [SQLite](https://github.com/hirsel-lang/sqlite), [formats](https://github.com/hirsel-lang/formats), [search](https://github.com/hirsel-lang/search) (BM25), [vectors](https://github.com/hirsel-lang/vector), [documents](https://github.com/hirsel-lang/doc), [durable effects](https://github.com/hirsel-lang/durable), and [blob upload and download](https://github.com/hirsel-lang/blob).
- Tools and text. [LLM clients](https://github.com/hirsel-lang/llm), [MCP clients and servers](https://github.com/hirsel-lang/mcp), [math](https://github.com/hirsel-lang/math), [regex](https://github.com/hirsel-lang/regex), [Markdown](https://github.com/hirsel-lang/markdown), and [CLI tools](https://github.com/hirsel-lang/cli).

Apps written in Hirsel include [Lash](https://github.com/hirsel-lang/lash), [One Million Checkboxes](https://github.com/hirsel-lang/checkboxes), and [Brownout](https://github.com/hirsel-lang/brownout).

The toolchain ships a pinned Global route for the unwitnessed preview registry at [pkg.hirsel.ai](https://pkg.hirsel.ai). Run `hirsel add <scope>/<pkg>@1` to add a package (passing `--allow KIND,...` after reviewing the consent card if the package reaches any capability kind), then `hirsel audit` to inspect its authority.

## For agents

Start with `hirsel help`. If it lists `hirsel explain index`, run it for the [task map](docs/index.md). Use the installed docs for the rules of your version.

- On installations with the signed docs bundle, run `hirsel docs search OWN-7` to find the rule and related examples, `hirsel docs show guide/primer` to read the installed primer, or `hirsel docs dump ./hirsel-docs` to export the bundle to a new directory. These commands work offline; pass an ID from `search` to `show` to read a subsection.
- On releases without the docs bundle, read the primer offline with `hirsel explain primer` or look up a rule with `hirsel explain RULE`.
- Read signatures and parameter modes with `hirsel inspect --core --interface` or `hirsel inspect --std --interface`.
- Run `hirsel check --json` for machine-readable diagnostics, `hirsel fix` to apply safe fixes, and `hirsel fmt .` to format code.
- Run `hirsel audit --json` for dependency authority and witness paths. Use `hirsel audit --since REV` to compare checked public APIs, affected callers and tests, and authority with a Git revision. Add `--json` for old and new facts by symbol.
- Get the schema of any command with `hirsel help check --json`, substituting its name for `check`.
- [hirsel.ai/llms.txt](https://hirsel.ai/llms.txt) · [hirsel.ai/llms-full.txt](https://hirsel.ai/llms-full.txt) · [skills/hirsel/SKILL.md](skills/hirsel/SKILL.md)

## Benchmarks

The benchmark suites live in the separate `hirsel-benchmarks` repository (not yet public). On `bench/multicore` (`independent256`: 256 independent seeds of 64,000 rounds each, 21 December 2026), Hirsel took 41.1 ms serially and 9.5 ms on eight workers against Go 1.27.4 at 25.7 ms and 4.7 ms — medians of three matched pairs on the efficiency cores of an i9-13900 without exclusive host access.

## License

[MIT](LICENSE) © 2026 Sam Galanakis
