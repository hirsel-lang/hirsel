# Hirsel task map

Find a guide, library or command.

Run `hirsel explain index` for this map. With the signed docs bundle, try `hirsel docs search "hot reload"` and open an ID or section with `hirsel docs show spec/cli#dev-loop`. Without the bundle, use `hirsel explain first-day`, `hirsel explain cookbook` and `hirsel inspect` offline.

## Getting started

- App or library: `hirsel new app` or `hirsel new app --lib`. In `app/`, run `hirsel check`, `hirsel test --all` and `hirsel run`. `guide/first-day`, `guide/packages#package-layout`
- Place: `hirsel new notes --place`. In `notes/`, run the `hirsel test` command that `hirsel new` prints and `hirsel dev`, then open the sign-in link. `guide/places`
- Learn the language with `hirsel docs show guide/primer` or `hirsel explain primer` without the bundle. `guide/cookbook` has worked examples.
- Install and toolchains: `guide/faq`, `guide/building`, `hirsel help toolchain`. Readiness: `guide/status`
- Working with a coding agent: `guide/with-agents`, `hirsel explain --agent-bundle`.

## Find docs, signatures and packages

- Offline guides, rules and symbols: `hirsel docs search "TOPIC"`, then `hirsel docs show ID` or `ID#anchor`.
- Command flags: `hirsel help run`; the schema with `hirsel help run --json`.
- Signatures: `hirsel inspect --std --module http --interface --filter response`, `hirsel inspect --core --interface --module list`. In a Place, inspect a dependency by alias with `hirsel inspect store --interface` or `hirsel inspect runner --interface`. `guide/capabilities`, `guide/std-api`
- Shipped standard-library source: inspect the installed `toolchain/lsp/std@1/src` tree (under the toolchain prefix) alongside `hirsel inspect --std --module <name> --interface --filter <text>`.
- Errors: `hirsel check --json` gives rule IDs; `hirsel explain OWN-7` explains one, `hirsel explain --list` lists all, `hirsel fix` applies safe fixes.
- Registry packages: `hirsel search decimal --registry`, `hirsel info hirsel.ai/decimal@1`, then `hirsel add` and `hirsel audit`. `guide/packages`, `spec/cli-tools#finding-libraries`

## Capabilities, grants and permissions (abilities)

- Effects arrive as parameters. Use `--grant Stdout` for output or `--dir PATH` for a directory. Network grants need rules; to listen on one loopback port: `hirsel run --grant 'Net=Listen 127.0.0.1/32 8080-8080'`. For tests, declare grants in `hirsel.hdata` and approve each kind: `hirsel test --all --grant Stdout`. `guide/first-day#read-a-file`, `spec/capabilities#cap-4-entry-grants`, `spec/net`
- Dependency authority: `hirsel audit`. `guide/packages#auditing-package-authority`

## HTTP, web servers, JSON, files and tasks

- Command-line arguments and environment: `guide/cookbook#1-cli-configuration-with-args-and-env`
- Files and directories (`std.file`, `std.dir`): `guide/cookbook#2-files-confined-directories-and-bounded-reads`
- Web UIs (default): use a **Place** (`/hirsel` WebSocket) serving plain HTML, CSS, and browser ESM via `hirsel.ai/assets` (`sdk: true`) with `hirsel sdk ts . -o web/dist/sdk/main --browser-only` (auto-refreshed by `hirsel dev`) — no npm/Vite/React/Svelte/Datastar or REST polling. `guide/places`, `guide/cookbook#live-updates-from-store`
- Raw HTTP server, router and JSON (`std.http`, `std.router`, `std.json`); client `std.http_client`: `guide/cookbook#3-http-server-parameterized-router-and-json-responses`
- Raw non-Place live refresh: `std.sse` / `std.websocket` with a `store.snapshot` cursor: `guide/cookbook#live-updates-from-store`
- Refuse cross-origin state changes with `std.http.origin_matches` or `std.http_origin` before POST, PUT, PATCH and DELETE: `guide/cookbook#refuse-cross-origin-state-changes`
- Tasks, channels and isolated units (`task`, `channel`): `guide/cookbook#5-task-fan-out-over-channels-and-isolated-units`, `spec/tasks`

## Store, Places and Runner

- Store is the embedded transactional database (`store.run`, tables, indexes). A Place is Hirsel's default web backend: it owns one Store, pushes live queries/feeds/rooms over `/hirsel` WebSocket, and serves plain HTML/CSS/ESM + generated browser SDK (`hirsel sdk ts --browser-only`). `guide/places`, `guide/place-store`, `guide/cookbook#4-store-typed-table-secondary-index-and-transactions`
- Standalone non-Place Store refresh compares `store.snapshot` cursors with `store.changes`, including commits from another process: `guide/cookbook#live-updates-from-store`
- Serve and edit a Place: `hirsel dev`; call it with `hirsel call`. `guide/places#follow-a-write-into-the-live-view`
- Specifications: `guide/store-spec`, `guide/runner-spec`, `spec/app`

## Durable workflows and restart-safe work

- Scheduled and retried jobs: call `triggers.declare_tables`, set `PlaceConfig.triggers` and use `triggers.write` in the creating transaction. Recurring jobs add `schedule.declare_tables` and `schedule.every`. `guide/places#add-a-room-or-a-scheduled-job`, `guide/runner-spec#12-1-lifecycle`
- External effects: commit the state change and an outbox row together, wait for `store.durable`, then send with a stable idempotency key. Delivery is at least once: the receiver deduplicates by that key, and the worker deletes the row after acknowledgement. `guide/place-store#transactions-isolation-and-boundaries`, `guide/fleet-and-scaling#why-hirsel-has-no-cross-place-2pc`
- Idempotent retried requests: `guide/place-store#add-a-recovered-transaction`
- Registry packages: `hirsel.ai/effect@1` (durable effects), `hirsel.ai/coordination@1` (outbox, delivery, quotas, reservations), `hirsel.ai/inbox@1` (deduplicated inbound messages). Read one with `hirsel info hirsel.ai/effect@1` before `hirsel add`.

## Testing and simulation

- `hirsel test`, property tests (`std.prop`), model checking (`std.model`), seeded faults (`std.sim`, `hirsel test --all --sim`). `guide/testing-and-simulation`, `guide/cookbook#9-testing`

## Hot reload, debugging and profiling

- Hot reload: `hirsel dev` rebuilds on save and keeps the Store; a failed build leaves the last working version live. Check the latest edit with `hirsel dev wait`. `spec/cli#dev-loop`
- Debugging: failing tests `spec/cli-tools#test-debugging`; record and replay `guide/recording`; panics `guide/building#symbolize-a-runtime-panic`; debugger input `guide/debug-bundle`; coverage `guide/coverage`
- CPU profile: `hirsel prof run . --out cpu.hprof`, then `hirsel prof top cpu.hprof`. `guide/cookbook#find-the-hot-spot`, `spec/cli-tools#cpu-profiles`
- Memory profile: `hirsel prof run . --mem --out mem.hprof`, then `hirsel prof peak-mem mem.hprof`. `spec/profiling`

## Deploy and publish

- Deploy a Place to a host: `hirsel deploy`. `guide/deploy`, `guide/first-day#deploy-a-place`
- Publish a library: `hirsel publish`. `guide/packages#enrolling-a-scope-and-publishing`
- Many hosts: `guide/fleet-and-scaling`

## Reference

- Specification: `spec/index`, command line `spec/cli`. Design: `guide/why`. Store operations: [recovery runbook](ops/store-recovery-runbook.md).

For contributors: [Way of working](agents/way-of-working.md) · [Concurrent lanes](hot-files.md).
