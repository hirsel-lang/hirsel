# Places in ten minutes

A Place is Hirsel's default stack for web applications: one binary runs application code beside a durable `store`, serves live `/hirsel` WebSocket queries, typed calls, feeds, and rooms through `runner`, and serves plain `index.html`, `app.css`, and `app.js` alongside the generated browser ESM + `.d.ts` contract (`hirsel.ai/assets` with `sdk: true`). No npm, Vite/bundler, React/Svelte, Datastar, or ad-hoc REST polling is required. Start with the notes Place, whose manifest declares `min_hirsel: "0.6.0"`. [Install a toolchain](FAQ.md#which-release-do-i-install).

```sh
hirsel new notes --place
cd notes
hirsel test --all
hirsel dev
```

Open the public address that `hirsel dev` prints over HTTP. In another terminal in `notes`, run `hirsel dev token` and paste the token into the sign-in form. Save a note and sign in to a second tab. The generated `README.md` also shows how to make a local sign-in link. Edit the same numbered note in the first tab and watch it update live in the second over `/hirsel` WebSocket without polling or reload. The starter declares `app.sdk(place, "ts", "web/dist/sdk/main")` inside its `web` assets. `hirsel dev` keeps the browser-only ESM + `.d.ts` bindings current in `web/dist/sdk/main/` and `web/dist/sdk/client/`; for standalone builds or releases, generate the same tree with `hirsel sdk ts . -o web/dist/sdk/main --browser-only`.

The tests use the grants that `tests.grants` declares. `hirsel new` prints the same command. It runs the two tests in `tests.hirsel`:

- `only_the_local_caller_can_write` calls `put_note` in a memory Store transaction to check the write rule.
- `the_served_place_admits_only_the_local_caller` starts the Place with `runner.fixture.start` on a memory Store with a fresh test signing key, wiring the same `bind` and `register` callbacks that `hirsel dev` passes to `runner.launch_factory` and `runner.serve_installed` through the test-only `place_service` helper. It checks that a stranger cannot open an editing session or modify notes, that the local caller's edit reads back through the `notes` query, and that the Place shuts down cleanly.

The Place's `Program.grants` in `hirsel.hdata` include `Telemetry`, `Tasks` and loopback `Net(Listen)`. `tests.grants` repeats them and adds loopback `Net(Connect)` so the test client can connect. Neither test reads `.dev-issuer.jwk`.

## Follow a write into the live view

The starter declares a table keyed by `u32`. Its value codec comes from the `Note` record. The schema keeps the table handle in `Tables`.

```hirsel
type Note: codec + send {
    owner: String,
    text: String,
}

type Tables: shareable + send {
    notes: store.Table[u32, Note],
}

fn schema(mut declaration: store.Declare) -> Result[Tables, store.Error] {
    let table: store.TableDecl[u32, Note] = store.declare_table(mut declaration, "notes")?
    Ok(Tables(notes: store.finish(mut declaration, take table)?))
}
```

Read `main.hirsel` and `web/` in the generated project:

- `respond_site` uses `assets.Site(dir, path: string.from(path), find: asset, sdk: true)` to serve `index.html`, `app.css`, `app.js`, `session.js`, and every module listed in `web/dist/sdk/<package>/modules.json` under `/sdk/<package>/<module>` with proper MIME types.
- `write_note` checks the caller through `put_note`, writes the row, and emits an edit event in the same transaction. The `notes` query exposes the table through a named slot.
- `web/session.js` opens `/hirsel` with `openPlace` from `./dist/sdk/main/place.js`, passing the credential callback (or `'anonymous'` for public Places) and `{profile: 'dev'}` on loopback HTTP.
- `web/app.js` subscribes with `place.subscribeDecoded.modules.main.entries.notes(undefined, onChange)` and mutates with `await place.call.modules.main.entries.write_note({id, text})`. Runner sends initial rows and pushes diffs to every subscribed tab whenever committed writes change the view; `place.observeState` tracks live connection state and automatic reconnect, and `place.reconnect()` retries on demand. The `note_edits` feed is a separate event subscription under `place.subscribeDecoded`, and presence rooms live under `place.room`. See [Store](../core/programs/store/README.md), [Runner](../core/programs/runner/README.md), and [SDK spec](spec/sdk.md).

## Change a table or query

If `hirsel dev` refuses a schema edit after you remove a table, declare the removal in `schema` with `store.former`. It drops that table and its rows. Use `store.renamed` when you want to keep the rows under a new name. For disposable dev data, stop `hirsel dev` and restart with `hirsel dev --fresh` to start with an empty dev-owned Store. You cannot combine it with `--store`.

A query's covered tables need named slots. For each name passed to `runner.cover`, register a matching `runner.table_slot` (or `runner.slot` for multi-slot queries) bound to the table and pass the slots to `runner.query`. If a subscription ends before the first result, check the `hirsel dev` terminal for a missing slot or a schema refusal. Set `hirsel dev --port 8080` if you need a stable loopback address. After saving a compiled edit, `hirsel dev wait .` exits 0 when that edit activates.

## Extend the Place and its Store

See the [Place Store guide](place-store.md) to add a recovered transaction, serve static files, or look up storage backends, durability, indexes, projectors and forks.

## Add a Room or a scheduled job

Use `runner.room` when sessions need to exchange presence or messages. Members with the same room entry and argument join the same Room. Its admission view determines what each caller may do. Keep notes in Store so they outlive a membership. See [Room behavior](../core/programs/runner/RUNNER-SPEC.md#4-subscriptions).

For scheduled work, call `triggers.declare_tables` when declaring the Store schema. Register the target entries in `PlaceConfig.triggers`. Granted entries also need an attempt mint in `PlaceConfig.grants.attempt`. Without entries or a mint, pending rows stay pending. See the [Runner lifecycle](../core/programs/runner/RUNNER-SPEC.md#121-lifecycle).

Use a Runner trigger for each job. For a reminder, use `triggers.write` to record the job and its due time in the transaction that creates the reminder. The serving Place drives pending triggers against its Store and records their outcomes. For a recurring job, pass the trigger tables to `schedule.declare_tables`, then use `schedule.every` as in the [schedule example](../core/programs/runner/schedule_laws.hirsel).

## Run the Place on a host

The starter names `startup` once in `runner.launch_factory`. Install and prepare
use the plan's trigger entries and member limits without opening the serving
inputs. The serving factory supplies live values through `provide`. Keep arguments
that control `HasArg` and `FirstValue` consistent across launches if they should
select the same arm.

Deploy the same application to a host with `hirsel deploy`. Fleet adds placement and movement across enrolled hosts. Generate new client bindings when you build a release. See [Deploy a Place](DEPLOY.md) and [Fleet](spec/fleet.md).
