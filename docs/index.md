# Hirsel task map

Run `hirsel explain index` for this map. Open any ID below offline, for example
`hirsel docs show guide/primer#5-views-mut-and-take`. Browse a longer guide with
`hirsel docs show guide/cookbook --brief` or search with `hirsel docs search "hot reload"`.

## Getting started

- First program? `hirsel new hello`, then in `hello/` run `hirsel check`, `hirsel test --all` and `hirsel run`. See `guide/first-day`, `guide/primer`.
- Library? `hirsel new app --lib`. See `guide/packages#package-layout`.
- Coding agent? Read the project's AGENTS.md and `guide/skill`. For worked tasks see `guide/with-agents`.
- Know another language? Check `guide/traps` for common mistakes. See everyday signatures in `guide/essentials`.
- Want runnable code? Browse `guide/runnable` or use `hirsel docs dump samples --examples` to get programs, expected outputs and focused tests.
- Installation, toolchains and editors — `guide/faq`, `hirsel help toolchain`, `guide/editors`, `guide/status`.

## Find docs, signatures and packages

- Does it exist? `hirsel search json --local` covers installed modules and locked packages. Read one declaration with `hirsel inspect --std --module json --interface --filter "fn parse("` or `hirsel inspect core.list.append_within --source`. See `guide/std-api`.
- Need a dependency? `hirsel search decimal --registry`, `hirsel info hirsel.ai/decimal@1`, then `hirsel add PACKAGE@VERSION`. Inspect by alias with `hirsel inspect ALIAS --interface`. See `spec/cli-tools#finding-libraries`.
- Which flags and JSON fields? `hirsel help run --json`. For a refusal use `hirsel check --json`, `hirsel explain OWN-7` and `hirsel fix --dry-run --json`.
- One flag? Try `hirsel docs show command/test#exact` or `hirsel docs search -- "test --exact"`.

## Reading and writing code

- Why did a move or mutation fail? `hirsel inspect --ownership FN` and `guide/primer#5-views-mut-and-take`.
- Can a callback wait? `guide/cookbook#let-the-callback-decide-whether-a-call-may-wait`.
- How do I append without allocating? `guide/cookbook#append-without-allocating`.
- How do I return an error? `guide/primer#6-errors-and-failures`.

## Capabilities, grants and permissions (abilities)

- Why is a grant needed? `hirsel inspect --why-grant Stdout`. Pass capabilities as parameters. Narrow with `host.read_only(d)` or `net.narrow(n, rules)`. Protect credentials with `Secret[T]` and `HIRSEL_RECORD_MODE=sealed`. See `guide/capabilities`, `spec/capabilities#cap-4-entry-grants`, `spec/secret`.
- A test lacks a grant? Check `tests.grants` and per-test overrides separately from program grants. See `guide/first-day#read-a-file`.
- Dependency authority changed? `hirsel audit --since BASE` and `guide/packages#auditing-package-authority`.

## HTTP, web UIs, JSON, files and tasks

- Arguments and environment — `guide/cookbook#1-cli-configuration-with-args-and-env`.
- Files and directories — `guide/cookbook#2-files-confined-directories-and-bounded-reads`.
- HTTP and JSON — `guide/cookbook#3-http-server-parameterized-router-and-json-responses`, `guide/cookbook#refuse-cross-origin-state-changes`.
- Live web UI with a Place or raw HTTP — `guide/cookbook#live-updates-from-store`.
- Tasks and channels — `guide/cookbook#5-task-fan-out-over-channels-and-isolated-units`, `spec/tasks`.

## Store, Places and Runner

- Build a Place with one Store, typed calls and live subscriptions. Run `hirsel new notes --place`, then `hirsel dev` in `notes/`. Open the printed public HTTP address and sign in with `hirsel dev token`. See `guide/places#follow-a-write-into-the-live-view`.
- Add a table, index or transaction — `guide/cookbook#4-store-typed-table-secondary-index-and-transactions`, `guide/place-store`, `guide/store-spec`.
- Check a single-host App with `hirsel inspect app.hirsel --json`. See `spec/app`, `guide/runner-spec`.

## Durable workflows and restart-safe work

- Schedule jobs in the creating transaction — `guide/places#add-a-room-or-a-scheduled-job`.
- Send an external effect after a crash? Commit an outbox row with state, wait for `store.durable`, then send with a stable idempotency key. Deduplicate at the receiver. See `guide/place-store#transactions-isolation-and-boundaries` and `guide/place-store#add-a-recovered-transaction`.

## Testing and simulation

- Run one test? Copy a full name from `hirsel test --list` into `hirsel test --exact NAME`. See `guide/cookbook#9-testing`.
- Run `@sim` simulations or `@rule` / `@prove` verification? Use `hirsel sim` (or `hirsel test --exact NAME --sim --seed 7`) and `hirsel prove`. For properties, schedules and fault injection see `guide/testing-and-simulation`, `guide/laws`.
- Write a GPU shader? Start with [a shared CPU and GPU function](spec/gpu.md#a-shared-cpu-and-gpu-function). Run `hirsel check MEMBER --gpu PLAN --watch` for diagnostics or `hirsel dev MEMBER --gpu PLAN -o FILE` to rebuild on save.
- Merge Hirsel files structurally? Use `hirsel merge BASE LEFT RIGHT`. See `guide/editors`.

## Hot reload, debugging and profiling

- Reload a Place on save with `hirsel dev`. Check the rebuild with `hirsel dev wait`. See `spec/cli#dev-loop`.
- Debug a test or replay a run — `spec/cli-tools#test-debugging`, `guide/recording`, `guide/debug-bundle`, `guide/coverage`.
- Find CPU costs with `hirsel prof run . --out cpu.hprof` and `hirsel prof top cpu.hprof`. See `guide/cookbook#find-the-hot-spot`.
- Find memory peaks with `hirsel prof run . --mem --out mem.hprof` and `hirsel prof peak-mem mem.hprof`. See `spec/profiling`.

## Deploy and publish

- Deploy a Place — `guide/first-day#deploy-a-place`, `guide/deploy`. Multi-host placement, sharding and orchestration belong in userspace. See `guide/fleet-and-scaling`.
- Publish a library — `guide/packages#enrolling-a-scope-and-publishing`.

## Reference

- Language and CLI — `spec/index`, `spec/cli`, `guide/why`. Documentation style — `guide/style`.
- Build from source: `guide/building`.
- Recover a local Store — `guide/store-recovery`. Check the on-disk layout in `guide/store-format`.
