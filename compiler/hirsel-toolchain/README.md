# Programmable toolchain

Import the `toolchain` module from `local/hirsel_toolchain@0`. It has no grants.
The laws in [laws.hirsel](laws.hirsel) use a complete in-memory workspace.

1. Supply a proposal and base, every member's manifest and files, root manifest
   for a workspace, both frozen locks when required, compiler and toolchain
   bytes with their expected SHA-256 digests, and published content keyed by
   library root. The caller must obtain expected digests from its trusted
   installation or policy. Checking a digest does not authenticate its issuer.
2. `open` checks the supplied bytes with the workspace analysis engine.
   `edit` consumes a snapshot and reuses the native sessions. Retain the old
   report to compare revisions. A missing file, pin or lock rejects the
   proposal. A source error produces diagnostics and blocks planning.
3. `check` returns the report, coverage and identity. `plan` takes a member,
   operation, target, profile, engine, explicit grant names and nonzero limits.
   Supply `All` or `Affected(revision)` from the guest evaluator’s
   `remote_test_client_plan` module in every test selection.
   Selection uses the compiler's exact and filter semantics. A bad selector
   is an error. A valid empty suite stops with `ZeroSelected`.
4. The source identity binds the proposal, base and canonical file tree,
   including supplied locks. Execution also binds the analysis revision
   (including test mode), compiler, toolchain, published roots, request and
   selected definitions. The execution digest correlates evidence. The
   compiler and test runner still own object and verdict cache keys.
5. `admit` checks a proposed authority against the plan. It performs no I/O
   and confers no capability. `resolve` distinguishes cached, fresh, failed,
   cancelled, refused and unknown results. A mixed cache report is cached
   and retains both counts. The session verifier creates production evidence
   after authenticating the signed records and their contents.

## Comparing checked tests

Call `baseline(snapshot, request)` while a revision is available. The result
owns package identities, effective bindings, input digests and checked test
names. Its revision identifies the source tree and launch inputs. Keep it
across `edit` without retaining the previous compiler sessions.

Use `plan_against` for one package and `compare_workspace` for selection
across members. Validate selectors first. An affected selection intersects
them with the consumers reached in the old or new graph. Only the declaring
member's own test bindings participate. When the comparison lacks evidence,
`complete` is false and the uncertain tests stay selected. Supplying the
wrong baseline is an error. Read `comparison(plan)` for the requested names,
selected names, removed tests, resolved dependency paths and untested consumers.
`All` with a baseline reports the same impact while retaining every requested
test. A changed package conservatively includes all its selected tests.

## Native clients

The standalone launcher includes the compiler and selected evaluator modules.
The in-memory package reaches the same operations through its workspace and
evaluator dependencies. The launcher does not open a second analysis session
on top of its existing compilation.

| Operation | Shared decisions | Native boundary |
| --- | --- | --- |
| Check, build, watch | `check.capture_located` returns the required inputs. `check.member_metadata` resolves effective dependencies. `remote_build_plan.admit_target` checks executable targets. | `driver.plan` reads requested paths. `driver_call.compile_request` checks or emits. Watch retains its compiler cache. |
| Lock, package, audit, vendor | `check.package_header` and `source.hdata` check versions. The commands share `dep_edit_cli.ops_discover_at` and lock operations in `prepared_pkg_ops`. | Directory and store access, archive verification and writes stay with the command. Frozen in-memory checks require the supplied locks. |
| Test and seeded simulation | `test_selection` validates selectors. `remote_test_client_plan.compare` computes impact and the frozen names per member. | `driver.freeze_tests` checks for source drift. `prepared_run.prepare` links those names. The existing runner supplies typed rows to `test_report.native`. |
| SDK | Pass `remote_build_plan.SdkKind` to `Sdk`. `remote_build_plan.sdk` validates the target and distinguishes protocol generation from a program description. | `prepared_sdk.serve` emits Rust, TypeScript or browser-only protocol files. Commands requiring a Place description report the unavailable child operation. |
| Fix | `request_fix.accept`, `splice_file` and `first_introduced` validate the combined edit and recheck. | The CLI checks before writing. The editor checks unsaved buffers and returns versioned edits. |
| Eval | `pure_eval.prepare`, the bounded guest evaluator and the value decoder serve both clients. | Pure evaluation rejects Store options before reading the operand. Dev evaluation decodes a socket reply. |

The native client calls `remote_build_plan.remote` and
`remote_test_client_plan.remote` directly for request validation. A valid
request still needs a separately authorized transport. The launcher has no
network grant. The worker byte protocols remain at process boundaries.
Replay decodes worker output into a typed verdict before rendering.

## Persistent development sessions

Call `develop` with the authenticated principal, a private sandbox ID,
the last durable sequence and an open snapshot. Use `current` with the
usual `check`, `baseline` and `plan` functions. `revise` consumes the session
and checks its source revision before applying incremental edits. A failed
edit leaves the caller without a replacement snapshot. Recover by opening
the exact intended bytes. Never silently reopen the base.

`reserve` checks the plan against that snapshot and allocates an attempt
in the same scope. A controller already managing its own snapshot and
sequence can call `begin` directly. Keep compiler state across edits. Run
each untrusted attempt under the existing [isolated supervisor](../../docs/spec/launch.md#runner-installation).
The controller must choose the installed profile and check that its actual
resource bounds fit the request. The worker receives no controller handles,
Depot credentials, operator grants or signing keys.

## Driving an attempt

The host supplies the compiler-produced frame and `Submission`, including
its digest, expected ordered partition keys and lengths or per-definition
execution and configuration keys. Use the installed compiler identity,
frozen selection and seed. Take the signer, tier, disputes and epoch from
current local trust policy. A worker cannot supply any of those expectations.
Only release builds and selected test or simulation plans can run here.

Call `advance` with the same plan, current authority and trust policy, a monotonic timestamp, the
cancellation flag and two scoped functions. It performs at most one exchange.

* `save` must atomically reserve a new principal, sandbox and sequence at
  version 1, then accept only the next version of that attempt. Persist
  the whole cursor before acknowledging. Never reuse a sequence after
  restart. Fence concurrent owners and reject stale versions. A failed
  write stops the caller with `Unknown`.
* `exchange` uses the authenticated [runner protocol](../../docs/remote-build-runner.md).
  Confirm the caller and deadline at dispatch. Send the runner only the
  identity headers, nonce and operation-specific data. The cursor stays
  local. Only `Submit` receives the frame. Builders first require a matching
  admission probe. The test route checks its profile locally. Bound reads,
  decompression, parsing and writes before allocating, respect the remaining
  custody deadline and return a local completion timestamp. Only the
  supervisor may report live rows. `ReadDepot` uses separate read authority.

A persisted `Poll` precedes PUT. Restore the latest trusted cursor with
`resume`, the same immutable inputs and current trust policy. Recovery reads
status under the same nonce. It never repeats a possibly delivered PUT.
A missing status triggers a bounded Depot lookup. Signed records alone can
prove a cache hit. Fresh tests require matching live rows as well. A
simulation refuses cached evidence. Cancellation needs a confirmed DELETE.
Drive pending cleanup through `ReleaseSlot` after a terminal reply.

The verifier accepts a single configured Ed25519 signer on a format-2
Depot index. It checks the signed record and the length, order, content
hashes and embedded key of a partition response. For host passes it
reconstructs the schema-3 verdict with the selected execution key, epoch,
target, compiler, config, trusted basis and evidence blobs. Tapes and results
share the result budget. No operation deploys, upgrades roots or obtains
credentials. See [the executable session laws](session_laws.hirsel) for
lost replies, replay fencing, cancellation and signed fixtures.

The library supplies the control flow and verifier. The embedding host owns
durable storage, authenticated transport and worker isolation. Installed-kit,
live runner and Depot checks belong to the Hirsel OS integration gate.

## Consumer acceptance

Compare an unsaved proposal with a fresh check of the same files. Include
a nested inherited alias and a pinned test dependency absent from the
ordinary lock. Remove that dependency, then try missing and stale locks
and a wrong pin. The test scope must follow the manifests.

Against the installed kit and an isolated runner, exercise denied execution,
zero selection, a signed build, cached and fresh tests, seeded replay,
cancellation and a lost upload reply followed by a controller restart.
Verify that recovery uses the same nonce for status and never uploads twice.
Check that a different principal cannot resume the cursor and that revoked
signers and altered evidence fail at consumption. Keep replay verdict
decoding at the existing process boundary.
