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
   and retains both counts. Only the test package can currently construct
   sample verified evidence. Neither a peer assertion nor a successful
   transport reply is a verified result.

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
| Check, build, watch | `check.capture_located` returns the required inputs. `check.member_metadata` resolves effective dependencies. `remote_build_plan.admit_target` checks executable targets. | `driver.plan` reads requested paths. `driver_call.compile_package` checks or emits. Watch retains its compiler cache. |
| Lock, package, audit, vendor | `check.package_header` and `source.hcfg` check versions. The commands share `dep_edit_cli.ops_discover_at` and lock operations in `prepared_pkg_ops`. | Directory and store access, archive verification and writes stay with the command. Frozen in-memory checks require the supplied locks. |
| Test and seeded simulation | `test_selection` validates selectors. `remote_test_client_plan.compare` computes impact and the frozen names per member. | `driver.freeze_tests` checks for source drift. `prepared_run.prepare` links those names. The existing runner supplies typed rows to `test_report.native`. |
| SDK | Pass `remote_build_plan.SdkKind` to `Sdk`. `remote_build_plan.sdk` validates the target and distinguishes protocol generation from a program description. | `prepared_sdk.serve` emits Rust, TypeScript or browser-only protocol files. Commands requiring a Place description report the unavailable child operation. |
| Fix | `request_fix.accept`, `splice_file` and `first_introduced` validate the combined edit and recheck. | The CLI checks before writing. The editor checks unsaved buffers and returns versioned edits. |
| Eval | `pure_eval.prepare`, the bounded guest evaluator and the value decoder serve both clients. | Pure evaluation rejects Store options before reading the operand. Dev evaluation decodes a socket reply. |

The native client calls `remote_build_plan.remote` and
`remote_test_client_plan.remote` directly for request validation. A valid
request still needs a separately authorized transport. The launcher has no
network grant. The worker byte protocols remain at process boundaries.
Replay decodes worker output into a typed verdict before rendering.

## Execution and consumer acceptance

Use the existing [runner protocol](../../docs/remote-build-runner.md).
Probe admission before submitting bytes. Bind the authenticated principal,
role, attempt nonce and execution identity, enforce request, expansion,
time, memory, progress, result and custody caps, and keep build and test
workers isolated from the caller, operator and signing credentials.
Use status reads for progress and DELETE for cancellation. A lost reply
remains unknown until reconciled against the journal and authoritative
Depot or test verdict. Never replay a nonce. At consumption verify signed
objects against the compiler's expected keys and lengths, or tester
signatures against the configured epoch, selection, counts and tape budget.
Only that verifier may create production evidence.

Exercise the consumer with an unsaved proposal, a nested inherited alias and
a test-only pinned library absent from the ordinary lock. Compare saved and
in-memory checks, remove the test dependency, then try missing and stale
locks, wrong pins, denied execution, zero selection, cached and fresh tests,
seeded replay, cancellation and lost-reply recovery. No operation deploys,
updates roots, obtains credentials or changes grants.
