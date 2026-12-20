# Places in ten minutes

A Place runs application code beside a Store. Store owns the durable rows and indexes. Runner handles authenticated calls and pushes updates to subscribers. Start with the notes Place on `v0.4.4-pre` or later (`v0.5.2-pre` is the current published prerelease; starter manifests on `main` declare `min_hirsel: "0.6.0"`). [Install a toolchain](FAQ.md#which-release-do-i-install).

```sh
hirsel new notes --place
cd notes
hirsel test --all
hirsel dev
```

Open the sign-in link printed in your terminal and save a note. Open the link in a second tab. Edit the same numbered note in the first tab and watch it update in the second. Dev generates browser bindings in `web/dist/sdk/main/`.

`hirsel test` runs the two tests in `tests.hirsel`. `only_the_local_caller_can_write` calls `put_note` in a memory Store transaction to check the write rule. `the_served_place_admits_only_the_local_caller` serves the Place with `runner.fixture.start` through the test-only `place_service` helper using the same `bind` and `register` callbacks that dev wires into `runner.launch_factory` and `runner.serve_installed`, on a memory Store and with a signing key the test makes for itself. It checks that a stranger cannot open an editing session and leaves the notes unchanged, that the local caller's edit reads back through the `notes` query, and that the Place shuts down cleanly. The Place's `Program.grants` in `hirsel.hdata` already include `Telemetry`, `Tasks` and loopback `Net(Listen)`; `tests` repeats them and adds loopback `Net(Connect)` so the test client can connect. The test never reads `.dev-issuer.jwk`.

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

Read `main.hirsel` in the generated project. `write_note` checks the caller through `put_note`, writes the row and emits an edit event in the same transaction. The `notes` query exposes the table through a named slot. The browser subscribes with `api.subscribeDecoded.modules.main.entries.notes(undefined)`. Runner sends initial rows and then diffs when committed writes change the view. The edit feed is a separate subscription for events. See [Store](../core/programs/store/README.md) and [Runner](../core/programs/runner/README.md).

## Change a table or query

If dev refuses a schema edit after you remove a table, declare the removal in `schema` with `store.former`. It drops that table and its rows. Use `store.renamed` when you want to keep the rows under a new name. For disposable dev data, stop dev and restart with `hirsel dev --fresh` to start with an empty dev-owned Store. You cannot combine it with `--store`.

A query's covered tables need named slots. For each name passed to `runner.cover`, register a matching `runner.table_slot` (or `runner.slot` for multi-slot queries) bound to the table and pass the slots to `runner.query`. If a subscription ends before the first result, check the Dev terminal for a missing slot or a schema refusal. Set `hirsel dev --port 8080` if you need a stable loopback address. After saving a compiled edit, `hirsel dev wait .` exits 0 when that edit activates.

## Extend the Place and its Store

See the [Place Store guide](place-store.md) to add a recovered transaction, serve static files, or look up storage backends, durability, indexes, projectors and forks.

## Add a Room or a scheduled job

Use `runner.room` when sessions need to exchange presence or messages. Members with the same room entry and argument join the same Room. Its admission view determines what each caller may do. Keep notes in Store so they outlive a membership. See [Room behavior](../core/programs/runner/RUNNER-SPEC.md#4-subscriptions).

For scheduled work, call `triggers.declare_tables` when declaring the Store schema. Register the target entries in `PlaceConfig.triggers`. Granted entries also need an attempt mint in `PlaceConfig.grants.attempt`. Without entries or a mint, pending rows stay pending. See the [Runner lifecycle](../core/programs/runner/RUNNER-SPEC.md#121-lifecycle).

Use a Runner trigger for each job. For a reminder, use `triggers.write` to record the job and its due time in the transaction that creates the reminder. The serving Place drives pending triggers against its Store and records their outcomes. For a recurring job, pass the trigger tables to `schedule.declare_tables`, then use `schedule.every` as in the [schedule example](../core/programs/runner/schedule_laws.hirsel).

## Run the Place on a host

Deploy the same application through Platform. Fleet adds placement and movement across enrolled hosts. Generate new client bindings when you build a release. See [Deploy a Place](DEPLOY.md) and [Fleet](spec/fleet.md).
