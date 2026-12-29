# Hirsel task map

Find a guide, library or command. Run `hirsel explain index` for this map. With the docs bundle, use `hirsel docs search "hot reload"` and `hirsel docs show spec/cli#dev-loop`; offline, use `hirsel explain first-day`, `hirsel explain cookbook` and `hirsel inspect`.

## Getting started

- App or library: `hirsel new app` or `hirsel new app --lib`; in `app/`, run `hirsel check`, `hirsel test --all` and `hirsel run`. `guide/first-day`, `guide/packages#package-layout`
- Place: `hirsel new notes --place`; run the printed `hirsel test` command and `hirsel dev`, then open the public HTTP address and sign in with `hirsel dev token`. `guide/places`
- Language and examples: `hirsel docs show guide/primer` (`hirsel explain primer` offline), `guide/cookbook`.
- Install, toolchains and status: `guide/faq`, `guide/building`, `hirsel help toolchain`, `guide/status`.
- Coding agents: `guide/with-agents`, `hirsel explain --agent-bundle`.
- Editor setup and Rust migration: `guide/editors`, `guide/porting-from-rust`.

## Find docs, signatures and packages

- Offline docs: `hirsel docs search "TOPIC"`, `hirsel docs show ID` or `ID#anchor`.
- Flags: `hirsel help run` (`hirsel help run --json` for schema).
- Signatures and std source: `hirsel inspect --std --module http --interface --filter response`, `hirsel inspect --core --interface --module list`, or by alias (`hirsel inspect store --interface`, `hirsel inspect runner --interface`), plus `toolchain/lsp/std@1/src`. `guide/capabilities`, `guide/std-api`
- Errors: `hirsel check --json` gives rule IDs; `hirsel explain OWN-7`, `hirsel explain --list`, `hirsel fix`.
- Registry: `hirsel search decimal --registry`, `hirsel info hirsel.ai/decimal@1`, `hirsel add`, `hirsel audit`. `guide/packages`, `spec/cli-tools#finding-libraries`

## Capabilities, grants and permissions (abilities)

- Effects are parameters: `--grant Stdout`, `--dir PATH`, or rules like `hirsel run --grant 'Net=Listen 127.0.0.1/32 8080-8080'`. Tests get the grants that `tests.grants` in `hirsel.hdata` declares. `guide/first-day#read-a-file`, `spec/capabilities#cap-4-entry-grants`, `spec/net`
- Dependency authority: `hirsel audit`. `guide/packages#auditing-package-authority`

## HTTP, web UIs, JSON, files and tasks

- CLI args and env: `guide/cookbook#1-cli-configuration-with-args-and-env`
- Files and dirs (`std.file`, `std.dir`): `guide/cookbook#2-files-confined-directories-and-bounded-reads`
- Web UIs (default): use a **Place** (`/hirsel` WebSocket) serving plain HTML/CSS/ESM via `hirsel.ai/assets` (`sdk: true`) and `hirsel sdk ts . -o web/dist/sdk/main --browser-only` (refreshed by `hirsel dev` with `app.sdk`) — no npm/Vite/React/Svelte/Datastar or REST polling. `guide/places`, `guide/cookbook#live-updates-from-store`
- Raw HTTP/JSON (`std.http`, `std.router`, `std.json`, `std.http_client`): `guide/cookbook#3-http-server-parameterized-router-and-json-responses`
- Non-Place live refresh (`std.sse`, `std.websocket`) with `store.snapshot` + `store.changes` cursor: `guide/cookbook#live-updates-from-store`
- Cross-origin guard: `std.http.origin_matches` or `std.http_origin` before POST, PUT, PATCH and DELETE: `guide/cookbook#refuse-cross-origin-state-changes`
- Tasks and channels (`task`, `channel`): `guide/cookbook#5-task-fan-out-over-channels-and-isolated-units`, `spec/tasks`

## Store, Places and Runner

- Store is the embedded transactional DB (`store.run`, tables, indexes). A Place is Hirsel's default web backend: owns one Store, pushes live queries/feeds/rooms over `/hirsel` WS, and serves HTML/CSS/ESM + browser SDK (`hirsel sdk ts --browser-only`). `guide/places`, `guide/place-store`, `guide/cookbook#4-store-typed-table-secondary-index-and-transactions`
- Serve, edit and call a Place: `hirsel dev`, `hirsel call`. `guide/places#follow-a-write-into-the-live-view`
- Specs: `guide/store-spec`, `guide/runner-spec`, `spec/app`

## Durable workflows and restart-safe work

- Scheduled/retried jobs: `triggers.declare_tables`, `PlaceConfig.triggers`, `triggers.write` in the creating transaction; recurring jobs add `schedule.declare_tables` and `schedule.every`. `guide/places#add-a-room-or-a-scheduled-job`, `guide/runner-spec#12-1-lifecycle`
- External effects: commit state and an outbox row together, wait for `store.durable`, then send with a stable idempotency key (at-least-once; receiver deduplicates, worker deletes after ack). `guide/place-store#transactions-isolation-and-boundaries`, `guide/fleet-and-scaling#why-hirsel-has-no-cross-place-2pc`
- Idempotent retries: `guide/place-store#add-a-recovered-transaction`
- Registry packages: `hirsel.ai/effect@1`, `hirsel.ai/coordination@1`, `hirsel.ai/inbox@1`. Inspect with `hirsel info hirsel.ai/effect@1` before `hirsel add`.

## Testing and simulation

- `hirsel test`, property tests (`std.prop`), model checking (`std.model`), seeded faults (`std.sim`, `hirsel test --all --sim`). `guide/testing-and-simulation`, `guide/laws`, `guide/cookbook#9-testing`

## Hot reload, debugging and profiling

- Hot reload: `hirsel dev` rebuilds on save and keeps the Store; check edits with `hirsel dev wait`. `spec/cli#dev-loop`
- Debugging: tests `spec/cli-tools#test-debugging`; record/replay `guide/recording`; panics `guide/building#symbolize-a-runtime-panic`; debug bundle `guide/debug-bundle`; coverage `guide/coverage`
- Profiles: CPU `hirsel prof run . --out cpu.hprof`, `hirsel prof top cpu.hprof` (`guide/cookbook#find-the-hot-spot`, `spec/cli-tools#cpu-profiles`); memory `hirsel prof run . --mem --out mem.hprof`, `hirsel prof peak-mem mem.hprof` (`spec/profiling`).

## Deploy and publish

- Deploy a Place: `hirsel deploy` (`guide/deploy`, `guide/first-day#deploy-a-place`). Publish a library: `hirsel publish` (`guide/packages#enrolling-a-scope-and-publishing`). Many hosts: `guide/fleet-and-scaling`.

## Reference

- Specs: `spec/index`, CLI `spec/cli`. Design: `guide/why`. Store ops: [recovery runbook](ops/store-recovery-runbook.md).
- Documentation style: `guide/style`.

For contributors: [Way of working](agents/way-of-working.md) · [Concurrent lanes](hot-files.md).
