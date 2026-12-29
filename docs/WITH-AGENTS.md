# Build with your coding agent

Use this guide with Claude Code, Codex, or Cursor. Start with one Place and give the agent an invariant you can test. Use the installed compiler's docs for language rules and the registry for package discovery.

## Step 1. Bootstrap a Place

Install a toolchain that supports Places, then run the starter and its tests. [Install Hirsel](https://hirsel.ai/docs/install/)

```sh
hirsel new my-place --place
cd my-place
hirsel test --all
```

Open `my-place` in your coding agent and have it read the scaffolded `AGENTS.md`, which points to the installed reference, the interface inspector, and the edit-and-verify loop. Run `hirsel help`; if it lists `hirsel explain index`, use that for the [task map](index.md). Even without the signed docs bundle, `hirsel explain cookbook` and `hirsel inspect --std --interface` work offline. With the bundle installed, try:

```sh
hirsel docs show guide/primer
hirsel docs search ownership --json
```

To give the agent the reference in one step, run `hirsel explain --agent-bundle`. It prints about 80 KB: the task map, the primer, every command, every rule title and every library module, with the command that prints one module's signatures.

Use `hirsel search` and `hirsel info` to query the registry and inspect a package card before adding a dependency. With an older CLI that predates those commands, open the [registry index](https://pkg.hirsel.ai/llms.txt) or the [decimal package card](https://pkg.hirsel.ai/p/hirsel.ai/decimal@1/overview.md) directly.

```sh
hirsel search decimal --pure --json
hirsel info hirsel.ai/decimal@1
```

## Step 2. Connect the registry MCP server and agent index

Add the registry as a remote HTTP MCP server in your agent's configuration. It exposes 12 discovery tools for tasks such as finding packages and symbols, reading interfaces and source, and checking reached authority.

**Claude Code**

```sh
claude mcp add --transport http hirsel-registry https://pkg.hirsel.ai/mcp
```

**Codex**

```sh
codex mcp add hirsel-registry --url https://pkg.hirsel.ai/mcp
```

**Cursor**

Add the server to `mcpServers` in `.cursor/mcp.json`.

```json
{
  "mcpServers": {
    "hirsel-registry": {
      "url": "https://pkg.hirsel.ai/mcp"
    }
  }
}
```

Give the agent the short documentation index (about 5.3 KB) and the registry index with this prompt.

```text
Read AGENTS.md and https://hirsel.ai/llms.txt. Use the installed docs for language rules.
Use https://pkg.hirsel.ai/mcp or https://pkg.hirsel.ai/llms.txt for package discovery.
Before adding a dependency, show its version, content root, public interface, and reached authority.
```

## Step 3. Give the agent a spec and run the checks

Commit the untouched starter in Git and mark that revision with a branch named `starter`. Pick one spec below and ask the agent to keep its changes in that project. Have it cite the package interfaces or examples it used.

### Notes with a power-cut test

> Extend the starter Notes Place with a caller-scoped request key. Write the note and its receipt in one Store transaction. Add a seeded `std.sim.fs` test that cuts power during the write and reopens the same Store. After recovery, retry the same request and assert there is one note and one receipt with the same note ID. Cover a durable commit whose reply was lost and a write interrupted before commit. Print the seed if an assertion fails.

Start with the [Place starter](https://hirsel.ai/docs/places/) and the [seeded disk example](https://hirsel.ai/docs/testing-and-simulation/#deterministic-simulation-hirsel-test---all---sim-stdsim).

### Place-first live board

> Build a shared checklist with one Place. Toggle an item through a Store transaction. Subscribe to the board query over the Place's `/hirsel` WebSocket, and serve plain `index.html`, `app.css`, and `app.js` with the generated browser ESM and `.d.ts` SDK from `hirsel sdk ts . -o web/dist/sdk/main --browser-only`, without npm, Vite, React, Svelte, Datastar, or REST polling. Open two browser tabs. Change one item in the first tab and check that the second updates without a reload. Add a test that asserts the subscribed query reflects the committed toggle.

Read [Places](PLACES.md) and [Follow a write into the live view](PLACES.md#follow-a-write-into-the-live-view) before adding the board.

### Rate-limited webhook worker

> Accept a webhook event ID and enqueue work in a Store transaction. Deduplicate deliveries by event ID. Drain the queue at a fixed rate with an explicit clock and a bounded batch size. Test duplicate delivery, exhausted quota, and resumption after time advances. Use simulated time and a fake receiver. If you add outbound delivery, give the receiver an idempotency key and test the lost-reply case.

Read [Testing and simulation](https://hirsel.ai/docs/testing-and-simulation/) for virtual time and the [coordination package](https://pkg.hirsel.ai/p/hirsel.ai/coordination@1/overview.md) for quotas and durable delivery.

Run the checks yourself against the saved starter revision.

```sh
hirsel check && hirsel audit --since starter && hirsel test --all
```

In CI, fetch the pull request's base and use it in the audit, for example `hirsel audit --since origin/main`. `hirsel check` checks types, capabilities, and dependency authority ceilings. The audit exits `2` if a workspace export gains a capability kind and prints the witness call path. Review launch grants too, since changing an allowed host or directory can keep the same capability kind. Read the assertions and the failure cases covered by `hirsel test`. The seeded fault tests belong in the project and run with its other tests. [Dependency audits](https://hirsel.ai/docs/spec/cli-tools/#auditing-dependencies)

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

## Step 4. Try durable agent approvals with Lash

[Lash](https://github.com/hirsel-lang/lash) keeps agent sessions and tool decisions in a Place. Use its offline Notes example at commit `78164cf3740130c3c4c398edb763053f912e3dee`. Use the toolchain named in that revision's README and follow the Notes build recipe from the repository root. The scripted provider needs no model key and makes zero paid model calls. [Pinned toolchain](https://github.com/hirsel-lang/lash/blob/78164cf3740130c3c4c398edb763053f912e3dee/README.md#the-hirsel-toolchain) and [pinned Notes recipe](https://github.com/hirsel-lang/lash/blob/78164cf3740130c3c4c398edb763053f912e3dee/notes/README.md#build-and-run)

1. Run the Notes example. The script starts with a Tuesday meeting note and calls `note_add` to save a new Thursday note. It requests `note_delete` for note `0`.
2. Inspect `held for approval: note_delete {"id":0}`. The program opens the Store after the first run goes idle and reads the pending approval. Lash binds the decision to the run's caller, tool revision, and exact repaired arguments.
3. The example commits the approval and resumes the Place. Check the `deleted note 0` tool result and the final note list, which contains only the Thursday note.
4. In a scratch copy of the pinned source, change the demonstration's `lash.Decision` in `notes/main.hirsel` from `allow: true` to `allow: false`. Rebuild and run from a fresh demo directory. Check the tool result and the final notes. The refusal keeps the Tuesday note as well as the new Thursday note. The sample's approval print and scripted final sentence are hard-coded, so use the tool result and rows as evidence.

Read the [approval rules](https://github.com/hirsel-lang/lash/blob/78164cf3740130c3c4c398edb763053f912e3dee/harness/README.md#repair-gates-and-approvals) for expiry, stale keys, and replayed decisions.
