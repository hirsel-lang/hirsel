# Hirsel decisions

## Language and compiler

- **Core string/byte hooks for Store interpolations.** Allow the core hooks `bytebuf.hex_chunk` and
  `string.append_decimal` reached by Store interpolations. The compiler emits these calls for
  byte-hex fields and single unsigned decimal fields in `string.push`.

- **Field labels and constructor evaluation order.** A field label selects a field, not an argument
  position; every live field is still supplied exactly once. Value constructors evaluate left to
  right and roll back completed operands in reverse evaluation order; finished layout, codec and
  drop order stay canonical. Wire-evolution defaults are decode-only, and a streaming writer still
  writes each field once at its final offset.

- **Explicit generic arguments (`f::[T](args)`).** `f::[T](args)` fixes a named function's type
  slots; `f[i](args)` indexes and calls. Explicit and inferred calls to the same instance share a
  key. PROG-9 `0x03` encodes header-occurring slots first, then phantom slots in declaration order,
  and only dictionaries for written bounds. Readers refuse `0x02`.

- **Lexical value shadowing.** Value names are lexical: a later local may hide an earlier binding,
  module value or prelude function. Its initializer sees the old environment; simultaneous
  parameter and pattern bindings remain unique. Shadowing changes lookup, not the identity, loans,
  destruction or debugger location of either binding.

- **Type-declaration bound assertions.** A type declaration may assert `plain`, `inert`,
  `noalloc_drop`, `packed` or `streamable`. The compiler proves each from the independently derived
  type summary for every instantiation its written constraints allow. A true assertion changes no
  bound, layout or dictionary; a false one refuses the declaration.

## Host, assets and recording

- **Asset generation garbage collection.** Collection removes every asset generation that is not
  named by the host's root set (`catalog_roots` names each deploy's `assets`, and also its
  `old_assets` while recovery may still select OLD: Preparing, ColdInstalling, Pending, Undecided),
  not held by a live child of this launcher (dedicated while its process lives, or packed while the
  pack host starts or serves it), and not staged since the fence. It also removes every blob that
  no kept generation or pending staging names, and every `.stage-*` and `.part-*` temporary that no
  pending staging writes. Deleting a group's asset roots on Delete is moot: nothing is written into
  a workdir.

- **Per-generation asset tree handoff.** A start serves its staged assets by the launcher handing
  the child its own generation's `tree` directory (dedicated children at fd 12 via `HIRSEL_ASSETS`,
  packed children by `SCM_RIGHTS` on the pack host's Start), and a read-only Dir grant whose first
  component the tree holds opens only in that tree (never the workdir); with a tree, a relative
  grant naming `..` is refused, and an absolute path skips the tree. One tree descriptor serves a
  grant at, under or above a staged root, including a nested root (`pub/dist`) under a `pub` grant.
  Describe and Preview get no tree, and Prepare needs none because its store is isolated.

- **Watched bind reader recovery.** Restart the watched bind reader after a failed `live` call and
  validate each subsequent probe against the latest committed Store snapshot.

- **Wire revisions.** Wire revision `hirsel.10` added optional trace context with the standard
  four-byte option tag; wire revisions have since advanced to `hirsel.17`. Any breaking wire layout
  change requires a new wire revision.

- **Recording modes for `Secret` grants.** Recording supports source-free
  (`HIRSEL_RECORD_MODE=none`), sealed (`HIRSEL_RECORD_MODE=sealed` with `HIRSEL_RECORD_KEY=PATH`),
  and plaintext modes without storing secret bytes in source-free or sealed tapes.

## Store hook allowlist

- **Store TLS refusal settings.** The Store hook allowlist includes `core@1/core/TlsSetting`, the
  payload of the `Settings` case in the already allowed `TlsFailure`. The
  [TLS settings contract](docs/spec/tls.md#profile-settings) reports the malformed setting on first
  use. The payload names the setting without granting authority.

- **Store integer helpers.** `core@1/int/div_ceil` and `core@1/int/next_power_of_two` are permitted
  in the frozen Store hook allowlist. Both are pure integer helpers and grant no authority.

- **Store cursor observation.** `core@1/log/cursor_reads` replaces `core@1/log/append_sampled` in
  the Store hook allowlist. A served call has no observation buffer and writes no witness evidence.
  Detached `.hrep` replay records cursor keys and bounds in storage it supplies before the call.
  Both paths must use the same guest cursor step budget. `Samples`, `SampleBuffer`, `samples` and
  `finish_samples` remain in the allowlist while detached replay uses them; remove each allowlist
  entry in the commit that removes its last use. The observation buffer is private to an attempt.
  Its layout can change independently of the `.hrep` wire format; a change to the wire bytes must
  bump the version and refuse the old format.

## Single-host Apps vs userspace topologies

Hirsel owns the core language, compiler, runtime, and single-host App primitives (`app.hirsel`,
Store, Runner, and single-host operation). Multi-host topologies, sharding, worker pools, and
cross-host application orchestration belong in userspace rather than inside Hirsel's core App
contract.

Where userspace builds on the optional Fleet control primitives (`fleet@1`), a sealed source may
contend for its Place with one F1 recovery permit on the original expected head, resuming serving
after winning the head CAS at the successor epoch, and a restarted target may contend under its new
incarnation. Place requests and replies use pinned peer identities and incarnations, the serving
worker checks its holding tenure and head epoch, and control RPC requires fresh controller
observations even when peers share a live Place link.
