# Compiler reuse models

Four TLA+ models of when the compiler may use a saved result instead of making it again. The rule
they share: a reused result is the one a fresh build of the same inputs gives. The
[checker](../gate/check/README.md) runs them as `compiler-reuse`, and the
[Lean proofs](../checked-ir/README.md) state the same rule for any program and any number of
inputs, without the interleavings.

| Model | What it covers |
| --- | --- |
| `CompilerSnapshot` | One build reading its inputs while somebody edits them. |
| `CompilerReuse` | Saved rows, the views that list them, and two builders publishing, dying and losing pages. |
| `CompilerPlan` | Which result words each function leaves out, when declarations, callers and cycles change. |
| `CompilerOutput` | Saved fragments, the placed image, the evidence beside it and a claim about both. |

## What a build may say about its sources

`CompilerSnapshot` has a constant `Tree`, because the promise depends on what is read.

- **`capture`** (an immutable capture or a Git projection) and **`stamped`** (sources that count
  their own changes): every file was there at one moment. `OneSnapshot` and `AnswerIsFresh` hold.
- **`mutable`** (a working directory): the build reads each source once, keeps the bytes, and its
  result, evidence and source digest describe exactly those bytes. It does not say the files were
  all there at one moment. `MixedWitness` reaches a build of files that never were.
- **`compared`** (a working directory whose contents are read again and compared): no more than
  `mutable`. `ReturnedWitness` reaches a mixed build that passes the comparison, by four edits that
  put earlier contents back. `OneSnapshot` must not be claimed for it.

For every tree, a read that fails stops the build and is never taken for a missing file, absence is
something this build saw, and a build opens only what a fresh one would.

## Worlds

Each world is searched whole. All use two builders, except `CompilerSnapshot` and `CompilerPlan`,
which follow one build and one sequence of builds.

| Config | Bounds |
| --- | --- |
| `CompilerSnapshot`, `Capture`, `Stamped` | three edits, one outage |
| `CompilerSnapshotStampedBack` | four edits, so that contents can return |
| `CompilerSnapshotProgress` | two edits, one outage |
| `CompilerReuse` | two edits, three builds |
| `CompilerReuseCrash` | one edit, three builds, one crash |
| `CompilerReuseDamage` | one edit, three builds, one page or root damaged or lost |
| `CompilerReuseProgress` | two builds, one crash, one damage |
| `CompilerPlan` | 96 first programs, four builds, any program after each |
| `CompilerPlanProgress` | the same with two builds |
| `CompilerOutput` | two builds, one edit, one crash, one misfiled fragment or rewritten output |
| `CompilerOutputEdits` | three builds, two edits |
| `CompilerOutputProgress` | two builds, one crash |

The builders are interchangeable, and the worlds that check only invariants use that symmetry.

## Laws, and the rule each fault removes

A `Negative` config removes one rule and must break exactly the law named here.

| Law | Faults |
| --- | --- |
| `OneSnapshot`: a stamped build's inputs were live together | `Unchecked`: answer without looking at the stamps again |
| `RecordIsWhatWasBuilt`: the recorded contents are the bytes built, and rebuilding them alone gives the same answer | `SecondRead`: record what the files hold afterwards |
| `AbsenceWasSeen`: an input recorded as missing was missing | `Absent`: take a failed read for a missing file. `Membership`: trust the last build's list of files |
| `OnlyWhatIsNeeded`: a build opens what a fresh one would | `Order`: check every saved read at once, not in the order made |
| `ReusedIsFresh`: a row a build takes has the fresh value | `Slot`: match by name. `Seal`: read damaged bytes. `KeepReads`: keep the old reads when the value did not change. `Unlisted`: carry a row the base view does not list |
| `ViewIsTrue`: a view lists only what is true of its snapshot | `Omitted`: keep rows nobody asked about. `Indirect`: judge a row only by its own reads. `Reread`: name the sources as they are at the end. `Merge`: add the loser's rows to the winner's view |
| `WinnerStays`: only a builder that pinned a root replaces it | `Overwrite`: skip the comparison. `Unlocked`: compare without the lock. `Count`: compare a count that can start again |
| `RootIsBacked`: a root names only pages that were written | `RootFirst`: publish before the pages. `Reclaimed`: do not look again under the lock |
| `PlanIsFresh`: a warm plan is the fresh plan | `Names`: replay on the body alone. `Turn`: change the visit order. `Wakeup`: lose a wake-up. `Sticky`: keep demand from earlier callers |
| `ReadersGetTheirWords`: no caller reads a word left out | `OldWords`: link a caller lowered for other words. `Reached`: count only reached callers. `LastCaller`: demand nothing when no caller is left |
| `ConventionsAgree`: caller and callee use one convention | `Convention`: reuse a function by its body alone. `Probe`: reuse an observation without what it depended on |
| `HeldIsReached`: the image holds what the roots reach | `Cycle`: let two functions keep each other |
| `ImageIsFresh`: the image is the one a build with no cache makes | `Origin`: trust the key a fragment is filed under. `OutputBase`: start from the output path. `Fixup`: carry an interval whose targets moved |
| `OutputIsWhole`: the output path holds one finished image | `InPlace`: write into the output |
| `NoFalseFinish`: a build that did not finish does not say it did | `Report`: a killed build reports what was there before |
| `PairIsLeft`: a build with nothing to do, or alone, leaves an image and its evidence | `Unpaired`: look at the image and not at the evidence |
| `ClaimIsAboutImage`, `ClaimIsExact`: an accepted claim is about this image and this bundle | `NoImage`: do not compare the image. `ImageOnly`: accept another build's evidence for the same image |

`OneRowEach`, `EachWasThere` and the plan's own `ImageIsFresh` are checked in every world too, but
no fault is aimed at them.

When a builder dies, its lock goes with it (`LockComesFree`), a caller that asks again is answered
(`Answered`), and what it staged is swept (`Swept`). `CompilerReuseHeldLock` keeps the lock and
`CompilerReuseAbandoned` has nobody ask again; both must break `Answered`. Each `Unfair` config lets
a build stop for ever and must break the model's own progress law.

Each `Witness` config must reach the state its `Never` invariant denies: a carried, matched, raced,
dropped, healed or orphaned row; a replayed, woken or discarded plan; a refused fragment, a torn
image and evidence pair, two bundles for one image.

## What each action stands for

Views and their root are the design for saved check and lowering rows. The compiler does not publish
them yet, so those actions are the contract for that writer. The rest names code in
`compiler/hirsel-compiler` and `tools/self-hosting`.

| Action | Implementation |
| --- | --- |
| Snapshot `Read`, `Refuse` | reading and capturing the sources, `capture_workspace_package` |
| Snapshot `Again` with `compared` | the second capture `prepared_verify.hirsel` compares after it exports evidence |
| Snapshot `Record` | `sources_sha256` in the evidence |
| Reuse `Reuse` | `proof_holds`, `unproven_rows`, `replays` and `outdated_proofs` in `native_session.hirsel`: every recorded input, or a listed row no change reaches |
| Reuse `Compute`, `Settle` | a new row with the reads just made; `save_discovery` for the lowering walk |
| Reuse `WritePage`, `Written` | `checkpoint_pages` and `atomic_write_rel`; each page is staged once |
| Reuse `Lock`, `Repair`, `Root` | `acquire_lock`, a second look at the pages, and the root's rename. The root is replaced only if its digest is still the pinned one, or if there is none to read |
| Reuse `Reclaim`, `Damage` | the capacity sweep, and a page `lookup_pack` refuses |
| Plan `Observe`, `Replay` | `plan_bodies` and `valid_probe` in `lower_function.hirsel` |
| Plan demand | `demanded`, `left_out` and `few_read` in `lower_demand.hirsel`: callers in the current program, reached or not |
| Plan `Lower` | `member_body_key` and `release_key`, and discovery from the current roots |
| Output `Take`, `Emit` | `carry_code`, and the fragment cache with the origin its producer wrote |
| Output `Link` | placement, with intervals carried from the retained image and never from the output path |
| Output `Publish`, `Record` | the image's rename, then the evidence's |
| Output `Start` with nothing to do | the unchanged build, which checks that the evidence names the image at the output path |
| Output `Accept` | `check` and `check_image` in `prepared_recheck.hirsel` |

## Found by the models

- A builder that waits until all its staged pages are present can be swept for ever. It writes each
  page once and looks again only under the lock, where nothing is swept.
- A root numbered by a count repeats a number after a root that could not be read. A builder that
  pinned the earlier one then replaces a view it never saw, so the root is compared by digest.
- Two builds that write one output can leave the image of one beside the evidence of the other after
  both have finished. A consumer refuses the pair, and the next build must notice it.

## Not modelled

Two different contents under one digest, more than two builders at once, a change of compiler rules
or target between builds (both are part of every key), reuse across different evidence bundles, and
the contents of a body: values stand for what a pass computes. A correct key does not show that the
pass that made the result was correct.

## Running

With the `proofs_check` helper from the [checker's README](../gate/check/README.md#running-it-locally),
from the checkout root:

```bash
proofs_check compiler-reuse --workers 2
proofs_check compiler-reuse --module CompilerReuse
proofs_check lean --module CheckedIR
```
