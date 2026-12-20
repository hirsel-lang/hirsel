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

## Native cutover

Keep argument parsing and rendering at the launcher boundary. Wire
`prepared_cli.launch_inner` and the driver argument parser to collect one
snapshot and request per operation. Replace the repeated selection and
planning in `prepared_driver.emit_run`, `prepared_run.prepare`,
`prepared_results.run_tests` and `prepared_sdk.serve` as each command moves.
Keep the existing emitter, test runtime and SDK generators. Delete displaced
walkers, subprocess planning and reporting adapters in the same change.
Compare selected definitions, exit codes, diagnostics and artifacts between
direct calls and the installed commands.

The launcher and editor now prepare expressions with `pure_eval.prepare`
and share the bounded guest evaluator and value decoder. Pure evaluation
refuses Store options before reading the operand. The compiler supplies repair spans and applicability directly.
`fix` and `source.fixAll` use the same edit batch, overlap checks, byte
splicing and diagnostic comparison. The editor rechecks unsaved buffers and
returns versioned edits. Native tests render typed evidence directly.
Tape replay accepts process output at the worker boundary and renders a
typed verdict.

Share manifest and minimum-version checks. Exercise installed docs lookup
and startup fallback separately. Produce typed diagnostics, explanations,
inspect and dev-control results at their sources. Derive human and machine
views from the same refusal, cap and incomplete-run data. Keep wire codecs
at process boundaries.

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
