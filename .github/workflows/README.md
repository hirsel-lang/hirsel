# Workflow policy

Each `NAME.yml` here is generated from the typed definition `tools/ci/check/workflows/NAME.hdata`. Edit the definition and run `hirsel run tools/ci/check -- workflows` from the checkout root. The definition's reader refuses an action not pinned to a full commit SHA, a checkout that keeps its credentials, a `needs` that names no job, and a runner outside the listed labels. Every workflow states its permissions and whether it has a concurrency group. Linux CI runs `hirsel run tools/ci/check -- workflows --check`, which refuses a workflow that differs from its definition or has none, a run script that pipes a `curl` download into a shell or unpacker, fetches `sh.rustup.rs`, runs `pip install` without `--require-hashes` or runs `brew install`, and a release canary whose `SMOKE_IMAGE` has no digest. It then lints every workflow with actionlint 1.7.10, whose binary SHA-256 `tools/ci/cli actionlint` pins: `actionlint fetch PLATFORM` downloads it read-only to `target/actionlint/actionlint` with an Exec policy for `curl`, `tar` and `chmod`, and `actionlint` runs it with a policy for that binary. With `git config core.hooksPath .githooks`, a commit that stages a workflow runs the same check, and actionlint too once it is fetched.

No workflow, nightly script or tool creates or comments on GitHub issues; failures surface as red jobs, logs, artifacts and the board.

Linux CI runs on pull requests and on dispatch (tier M). Its main clock, and tier N's, is the host timer `tools/ci/cli cadence` (`hirsel-ci-cadence.timer`, every 15 minutes), not GitHub's `schedule`, which dropped the hourly cron and ran daily crons hours late: a tick dispatches Linux CI at origin/main through `tools/ci-dispatch` unless a Linux CI run on main is in flight or HEAD already carries `ci/main`, Linux full unless one of its runs on main is in flight or was created since the last 00:10Z, and the Simulation nightly (`sim.yml`) the same way after 01:15Z. A main run tests `<TESTED>..HEAD`, where TESTED is the newest first-parent ancestor carrying a completed `ci/main` status, searched over the whole history; a HEAD with none fails the plan. It runs the native compiler gates, the source lints, the release records, the quinn interop and the proofs, then posts `ci/main` on HEAD: green iff every failing label is in `tools/ci/known-reds.hdata`. Every tier-M main run then posts `ci/watchdog` on main's head, and so does CI watchdog (`watchdog.yml`) every 4 hours from GitHub's schedule: red when the newest `ci/nightly` is over 30 h old or missing, or when a main commit landed over 2 h ago (committer date) has no `ci/main` on it or a descendant. The schedule is the one clock off the host, so a dead host timer still turns `ci/watchdog` red, as late as GitHub runs the cron. Linux full (`linux-full.yml`, tier N) runs once a day after 00:10Z from the host timer, and on dispatch: the direct Hirsel tests in 16 parts, the TLA cells and the workspace law board, which names each red law with its own label (`law:<package>@<major>/<module>/<law>`, `law:<package>@<major>:infra` for a member that failed with no red law to name, `law:board:infra` when the board wrote no labels), then posts `ci/nightly` with the same known-reds rule. The release workflow calls it strict, where every red fails. Known reds still run and are listed in the job summary; a new red names its label, window and owner area. Mac CI allocates one Mac at 03:30 UTC for the host platform assertion and one APFS cycle in the public repository. Manual Mac CI dispatch selects `fast` or `apfs-cycle`. Use `tools/ci-dispatch` on the exact ref. The exact release call adds the Linux-to-Darwin corpus parity. Timer, ordinary branch diagnostic and exact release runs use separate concurrency groups. A lane's own build and lint are the landing gate.

Seed build (`seed-build.yml`) runs `tools/compiler-cycle native` from the pinned seed on pushes to `main`, and then `tools/compiler-cycle config-exporter`, so a commit the seed cannot build, or whose config exporter does not build, shows within one run. It lets the running build finish and keeps only the newest push waiting, because pushes arrive faster than a build ends. It blocks no landing.

Nightly (`nightly.yml`) runs at 01:40Z and on manual dispatch, on `main` only. It builds and qualifies a rolling `nightly` tag without profiles and holds no key or catalog credential; the signing host checks its artifacts with `tools/toolchain-dist/sign-release nightly --run <id>`. Its `support-laws` job tests the packages Linux CI leaves out, opens the profile timeline page in Chrome and runs the SDK client's board laws in Node.

`tools/ci/check -- reach` lists each package with tests that no workflow runs, and each known-reds entry or owner area that no workflow can report. Linux CI runs the same census with the `tools/ci/check` laws. `tools/ci/check/reach/exceptions.hirsel` holds the packages that are staged before testing and the gaps, with a reason each. Linux full also names rotten known reds in its job summary: a label that passed in this nightly and the one before, and was listed before both. A rotten entry does not turn the status red.

Linux CI discovers packages with tests anywhere under `tools/perf/portable/workloads/` when the
`PackageLaws` step runs. `hirsel run tools/ci/check -- portable-laws` prints the rows it adds to the
sharded table. Each uses `--frozen --package-store core/vendor`. For a different store or extra
grants, add an explicit row to `PackageLaws` in `tools/ci/check/workflows/linux-ci.hdata`. If a
package needs a helper built first, run its whole suite in the staged job. Discovery and `reach`
use the same manifest census and leave packages with explicit whole-suite commands out of the
default rows.

The loopback TLS and signing fixtures in the Python test harnesses need
Go 1.18 or newer on the test host. The QNS endpoint image uses GnuTLS certtool to convert the
runner's certificate chain and key to DER.

Additional scheduled workflows on `main` (each also supports `workflow_dispatch`):

- `sim.yml`: the nightly Simulation, daily at 01:15Z and from the host cadence timer when that cron is late. One build job, 8 shards that each prepare a day-rotated slice of the simulation laws and sweep fresh seeds on a local executor until 45 minutes after the shard started (shard 0 also runs the negative control, W2 cross-build, ACE and both second witnesses), then a verdict that joins them into one night receipt and goes red on a failing seed. The seed ledger is the `sim-night` artifact; receipts, the failure history and the last green W2 set are assets of the `sim-nightly` release, which only the verdict job writes. Dispatch with `laws` for a focused night.
- `tree-sitter.yml`: daily at 04:05Z (and on grammar, spec, or README SVG pull requests).
- `darwin-antirot.yml`: dispatched by the host cadence timer (`tools/ci/cli cadence`) when a landing touches a Darwin path, and daily at 04:15Z.
- `release-validate.yml`: daily at 05:17Z (and via `release.yml`).
- `formal-proofs.yml`: `proofs-tla`, one matrix cell per Store, Runner, Fleet, Places, compiler reuse and Lean proof module plus fresh-trace cells (`proofs/gate`): real TLC with its mutants, holes, witnesses and traces, Veil, and the non-Veil Lean suites. Called by Linux CI (`proofs-tla`, cells with inputs changed since TESTED), by nightly (`fresh-traces`), and by Linux full (every cell, nightly); dispatchable with an optional `base`. It reports `gate:tla-<cell>`.
- `qns-http3.yml`: weekly on Mondays at 03:37Z. Dispatch on the target ref with
  `peer=both`, `peer=quiche`, or `peer=quinn` for changes to QUIC or HTTP/3.
  The `qns-http3` artifact records each selected cell's QNS result, negotiated
  ALPN and transfer digests. The Linux CI Edge QNS preparation gate still
  runs its own self-interop cases. Linux CI's `qns-quinn` job runs one quinn
  cell, `--cases goaway`, on pull requests and runs that change the Edge
  HTTP/3 path: quinn fetches 1 MiB from a server that starts its GOAWAY drain
  once it accepts the request, and the trace must show GOAWAY IDs that never
  increase and end one stream past the request (RFC 9114 §5.2). Linux CI's
  `h3spec` step runs h3spec 0.1.15 on the same paths through
  `tools/qns/gate`. Its known-reds entry is `gate:h3spec`.

`store-apfs.yml` accepts an explicit public-repository dispatch. The default runs one cycle. The deep mode runs three 180-minute shards from an exact release ref or through the macOS release call, with all checkouts pinned to the planned source SHA. A Mac cannot build its own compiler, so the Linux job cross-builds the kit with `.github/actions/build-mac-kit`, and the Mac jobs here and in `mac-ci.yml` check its digest and signature with `.github/actions/mac-kit`. GitHub takes both actions from the commit being tested, so a run whose `source_commit` is older than these actions fails.

Secret scanning runs on pull requests and pushes to `main`. On Linux x86-64,
install the CI scanner with `tools/ci/cli` (`gitleaks install`, using the
`gitleaks-install` policy from `tools/ci/exec_policy`). With
`git config core.hooksPath .githooks`, Git scans outgoing commits before pushing.
Run `.githooks/scan-secrets --staged` to check the index before committing.
Add exceptions to `.gitleaks.toml` only after verifying the exact fixture.

## Library release tags

`tools/ci-dispatch laws.yml vX.Y.Z -R hirsel-lang/NAME --push-tag` tags the head of a library's `main`; add `--dry-run` to run only the checks. It starts no workflow. It refuses a held or private repository, a tag that exists or differs from the package manifest, a head whose newest `laws.yml` run is not green, and a repository where the tag or its release would start a workflow that can publish. A GitHub read that fails is a refusal. Then make the release with `gh release create vX.Y.Z --verify-tag -R hirsel-lang/NAME`.

## Deleting bootstrap seeds

`tools/ci-dispatch seed-build.yml bootstrap-XXXXXXXX --delete-seed` deletes an obsolete bootstrap seed release and tag from `hirsel-lang/hirsel`; add `--dry-run` to run only the scan. Before deleting anything, it scans every non-archived `hirsel-lang/*` repository's default-branch `.github/workflows/*.{yml,yaml}`, `.github/actions/*/*.{yml,yaml}`, and `hirsel-lang/hirsel`'s `tools/compiler_cycle/seed.py`. Any matching pin or unreadable GitHub response refuses the deletion.

## Editor clients

The [editors repository](https://github.com/hirsel-lang/editors) checks the
client queries and mock servers. To test a client update with the candidate
Hirsel server, put the full public editor commit in `editors/clients.rev`.
Linux CI and `editor-release.yml` both use that pin. To stage the same source
locally, fetch that commit into an empty Git repository and check it out detached.

Editor tags and releases belong to Hirsel. The tag must match the pinned VS Code
package version. Approval covers the Hirsel commit containing the pin. A manual
dispatch builds and tests the VSIX without publishing it.
