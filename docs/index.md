# Hirsel task map

Start here to find the guide, library and command for a common task: getting started, the language, permissions, HTTP and JSON, Store and Places, durable workflows, hot reload, debugging, profiling and deployment.

Open an ID below with `hirsel docs show guide/places`, or a section with `hirsel docs show guide/place-store#add-a-recovered-transaction`. Search them with `hirsel docs search "durable workflow"`. Print this map with `hirsel explain index`. If `hirsel docs` reports a missing bundle, `hirsel explain index`, `hirsel explain primer`, `hirsel explain cookbook` and `hirsel inspect` still work offline, and every guide is at <https://hirsel.ai/docs/>.

## Getting started

- New project: `hirsel new app` (app), `hirsel new app --lib` (library), `hirsel new notes --place` (Place). Then `hirsel check`, `hirsel test`, `hirsel run`. `guide/first-day`
- Learn the language: `hirsel explain primer`, worked examples in `hirsel explain cookbook`. `guide/primer`, `guide/cookbook`
- Install and toolchains: `guide/faq`, `guide/building`, `hirsel help toolchain`
- Working with a coding agent: `guide/with-agents`

## Find docs, signatures and packages

- Offline guides, rules and symbols: `hirsel docs search "TOPIC"`, then `hirsel docs show ID` or `ID#anchor`.
- Command flags: `hirsel help run`; the schema with `hirsel help run --json`.
- Library signatures: `hirsel inspect --std --interface --filter json`, `hirsel inspect --core --interface --module list`. In a project, `hirsel inspect store --interface` reads a dependency by alias. Module overview: `guide/capabilities`, `guide/std-api`
- Errors: `hirsel check --json` gives rule IDs; `hirsel explain OWN-7` explains one, `hirsel explain --list` lists all, `hirsel fix` applies safe fixes.
- Packages to add (the registry, not installed docs): `hirsel search decimal --registry`, `hirsel info hirsel.ai/decimal@1`, then `hirsel add` and `hirsel audit`. `guide/packages`, `spec/cli#finding-libraries`

## Capabilities, grants and permissions

- Effects arrive as parameters (`Stdout`, `Dir`, `Net`, `Clock`). Grant them with `hirsel run --grant Net` or `--dir PATH`, or in `hirsel.hcfg`. `guide/first-day#grant-a-capability-to-a-test`, `spec/capabilities#cap-4-entry-grants`
- Dependency authority: `hirsel audit`. `guide/packages#auditing-package-authority`

## HTTP, web servers, JSON, files and tasks

- Command-line arguments and environment: `guide/cookbook#1-cli-configuration-with-args-and-env`
- Files and directories (`std.file`, `std.dir`): `guide/cookbook#2-files-confined-directories-and-bounded-reads`
- HTTP server, router and JSON (`std.http`, `std.router`, `std.json`); client `std.http_client`: `guide/cookbook#3-http-server-parameterized-router-and-json-responses`
- Tasks, channels and isolated units (`task`, `channel`): `guide/cookbook#5-task-fan-out-over-channels-and-isolated-units`, `spec/tasks`

## Store, Places and Runner

- Store is the embedded transactional database (`store.run`, tables, indexes). A Place is a durable service that owns one Store and serves entries and live queries through the Runner (`runner`). `guide/places`, `guide/place-store`, `guide/cookbook#4-store-typed-table-secondary-index-and-transactions`
- Serve and edit a Place: `hirsel dev`; call it with `hirsel call`. `guide/places#follow-a-write-into-the-live-view`
- Specifications: `guide/store-spec`, `guide/runner-spec`, `spec/app`

## Durable workflows and restart-safe work

- Scheduled and retried jobs: Runner `triggers.write` in the creating transaction; recurring jobs with `schedule.every`. `guide/places#add-a-room-or-a-scheduled-job`, `guide/runner-spec#12-6-claimed-work`
- External effects: write an outbox row in the transaction and send it from a worker. `guide/place-store#transactions-isolation-and-boundaries`, `guide/fleet-and-scaling#why-hirsel-has-no-cross-place-2pc`
- Idempotent retried requests: `guide/place-store#add-a-recovered-transaction`
- Registry packages: `hirsel.ai/effect@1` (durable effects), `hirsel.ai/coordination@1` (outbox, delivery, quotas, reservations), `hirsel.ai/inbox@1` (deduplicated inbound messages). Read one with `hirsel info hirsel.ai/effect@1` before `hirsel add`.

## Testing and simulation

- `hirsel test`, property tests (`std.prop`), model checking (`std.model`), seeded faults (`std.sim`, `hirsel test --sim`). `guide/testing-and-simulation`, `guide/cookbook#9-testing`

## Hot reload, debugging and profiling

- Hot reload: `hirsel dev` rebuilds on save and keeps the Store. `spec/cli#dev-loop`
- Debugging: failing tests `spec/cli#test-debugging`; record and replay `guide/recording`; panics `guide/building#symbolize-a-runtime-panic`; debugger input `guide/debug-bundle`; coverage `guide/coverage`
- CPU and memory profiles: `hirsel prof run`, then `hirsel prof top FILE.hprof`. `guide/cookbook#find-the-hot-spot-with-hirsel-prof`, `spec/cli#cpu-profiles`

## Deploy and publish

- Deploy a Place to a host: `hirsel deploy`. `guide/deploy`, `guide/first-day#deploy-a-place`
- Publish a library: `hirsel publish`. `guide/packages#enrolling-a-scope-and-publishing`
- Many hosts: `guide/fleet-and-scaling`

## Reference

- Specification: `spec/index`, command line `spec/cli`. Status and compatibility: `guide/status`. Design: `guide/why`. Store operations: [recovery runbook](ops/store-recovery-runbook.md).

For contributors: [Way of working](agents/way-of-working.md) · [Concurrent registrations](hot-files.md).
