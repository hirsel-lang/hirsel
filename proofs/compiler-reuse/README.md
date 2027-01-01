# Compiler reuse models

Seven TLA+ models of when the compiler may use a saved result instead of making it again. The rule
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
| `CompilerShared` | Several test programs of one run that go on from one check of all their tests. |
| `CompilerHistory` | The saved history file, `state.hbin`: commands that save, read, drop a bad page and compact it, killed at any step, and power cuts. |
| `CompilerPublish` | The publisher slots that carry a build to that file, their guards and receipts, and the handoff of a build's flight lock. |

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

Each world is searched whole. All use two builders or commands, except `CompilerSnapshot`,
`CompilerPlan` and `CompilerShared`, which follow one build, one sequence of builds and one run.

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
| `CompilerShared` | three programs, each test with at most two features, one edit |
| `CompilerSharedPair` | two programs with any two tests, one edit |
| `CompilerSharedLong` | four programs, each test with at most one feature, one edit |
| `CompilerHistory` | two targets, three saves, two stops |
| `CompilerHistoryDamage` | two targets, three saves, one damaged page and the drops it causes, one stop |
| `CompilerHistorySwap` | two targets, three saves, one compaction, one stop |
| `CompilerHistoryCut` | two targets, two saves, one compaction, one power cut |
| `CompilerHistoryProgress` | two saves, one stop, one damaged page |
| `CompilerPublish` | three builds of two keys, two slots |
| `CompilerPublishCrash` | the same with one build or publisher killed |
| `CompilerPublishDamage` | two builds, two slots, one kill, one damaged stream |
| `CompilerPublishProgress` | two builds, one slot, one kill |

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
| `ImageIsItsOwn`: a program's image does not depend on the programs it was checked with | `Beside`: use a fact of a test that this program does not run. `Callers`: count the callers in the other tests. `Terms`: go on from a check whose rounds read other inputs |
| `ReadersGetTheirWords`, in `CompilerShared` too | `First`: use what the first program reaches |
| `AcceptedAlone`: an accepted program is accepted by itself | `Grants`: judge every program by the first one's grants. `Kept`: go on from a check that was refused |
| `RefusedAlone`: a refused program is refused by itself | `Blamed`: refuse a program because the joint check was refused |
| `OneCapture`: the programs of a run are built from one capture | `Reread`: read the sources again for each program |
| `HeldFits`: the held module is the one the held state is about | `Continue`: build the next program after one was refused |
| `RootStays`: the history opens at the last save that finished | `SameSlot`: write the slot in use. `Unsealed`: open a slot without its digest. `Newest`: do not fall back to the other slot |
| `TargetsStay`: what was saved stays named until its target is saved again or its own page is damaged | `Unlocked`: save without the lock. `Renamed`: save to a file that lost its name. `Wipe`: empty the history for one bad page. `Blind`: drop a page without a second look under the lock. `Stale`: compact without the saves made meanwhile. `SwapUnlocked`: swap without the lock |
| `PagesStay`: no save writes over a page the history names | `InPlace`: write a page where an old one is |
| `ReadsAreWhole`: a reader gets the page its index names, or nothing | `Unverified`: do not check the page's digest |
| `GenerationsRise`: each finished save has a greater generation | `Restart`: count an emptied history from one again |
| `CutsKeepTheRoot`: a power cut takes at most the one save that the disk had not caught up with | `Unsynced`: rename a compacted copy before it is on disk |
| `HeldSlotsStay`: nobody takes a slot in use | `Unguarded`: take a slot without its guard. `Peeked`: do not read the receipt again under the guard |
| `SavedIsWhole`: only a whole stream is saved | `Undigested`: do not check the stream's digest |
| `ReceiptsAreTrue`: a receipt that says saved is about a finished save | `Early`: write the receipt first |
| `OwnReceipt`: a build reads the outcome of its own ticket | `Unstamped`: find a receipt by its slot alone |

`OneRowEach`, `EachWasThere` and the plan's own `ImageIsFresh` are checked in every world too, but
no fault is aimed at them.

When a builder dies, its lock goes with it (`LockComesFree`), a caller that asks again is answered
(`Answered`), and what it staged is swept (`Swept`). `CompilerReuseHeldLock` keeps the lock and
`CompilerReuseAbandoned` has nobody ask again; both must break `Answered`. Each `Unfair` config lets
a build stop for ever and must break the model's own progress law. A command that saves ends
(`Ends`), which `CompilerHistoryHeldLock` must break by keeping a dead command's lock. A build that
waits for a flight is answered (`Answered`) and a dead party's slot comes free (`SlotsComeFree`);
`CompilerPublishHeldFlight` and `CompilerPublishForever` must break them.

Each `Witness` config must reach the state its `Never` invariant denies: a carried, matched, raced,
dropped, healed or orphaned row; a replayed, woken or discarded plan; a refused fragment, a torn
image and evidence pair, two bundles for one image; programs that all go on from one check, a
program checked apart between two that share, a refused joint check whose programs all pass, a
refused program after an accepted one, an edit before a program goes on; a torn slot, a target
spared by another's bad page, a page saved again before it is dropped, a save that finds the file
renamed, a save that lands during a compaction, two unsynced saves lost to one power cut; full
slots, a late ticket, a leftover stream, a slot taken over, a build repeated in the handoff.

## What each action stands for

Views and their root are the design for saved check and lowering rows. The compiler does not publish
them yet, so those actions are the contract for that writer. The rest names code in
`compiler/hirsel-compiler` and `tools/self-hosting`.

| Action | Implementation |
| --- | --- |
| Snapshot `Read`, `Refuse` | reading and capturing the sources, `capture_workspace_package` |
| Snapshot `Again` with `compared` | the second capture `prepared_verify.hirsel` compares after it exports evidence |
| Snapshot `Record` | `sources_sha256` in the evidence |
| Reuse `Reuse` | `proof_holds`, `replays` and `outdated_proofs` in `native_session.hirsel`: every recorded input, or a listed row no change reaches |
| Reuse `Compute`, `Settle` | a new row with the reads just made; `save_discovery` for the lowering walk |
| Reuse `WritePage`, `Written` | `checkpoint_pages` and `atomic_write_rel`; each page is staged once |
| Reuse `Lock`, `Repair`, `Root` | `acquire_lock`, a second look at the pages, and the root's rename. The root is replaced only if its digest is still the pinned one, or if there is none to read |
| Reuse `Reclaim`, `Damage` | the capacity sweep, and a page `lookup_pack` refuses |
| Plan `Observe`, `Replay` | `plan_bodies` and `valid_probe` in `lower_function.hirsel`. Every visit is saved, and a visit replays any saved one of its function that fits |
| Plan demand | `demanded`, `left_out` and `few_read` in `lower_demand.hirsel`: callers in the current program, reached or not. A test program counts only the callers its tests reach, and lowers no other body: that is `words` in `CompilerShared` |
| Plan `Lower` | `member_body_key` and `release_key`, and discovery from the current roots |
| Output `Take`, `Emit` | `keep_pages`, and the fragment cache with the origin its producer wrote |
| Output `Link` | placement, with intervals carried from the retained image and never from the output path |
| Output `Publish`, `Record` | the image's rename, then the evidence's |
| Output `Start` with nothing to do | the unchanged build, which checks that the evidence names the image at the output path |
| Output `Accept` | `check` and `check_image` in `prepared_recheck.hirsel` |
| Shared `GoesOn`, `terms` | `goes_on` and `shared_terms` in `check_shared.hirsel` |
| Shared `Together` | `member_check` in `prepared_saved_build.hirsel`, with `check_checkpoint_shared` |
| Shared `Apart` | `selected_check`: the narrow check of a program whose check is known to pass, or the last program |
| Shared `GoOn`, `Finish` | `shared_finish` in `prepared_account.hirsel`, with `finish_shared` |
| Shared `Leave` | `leave_module` |
| History `Lock`, `Write` | `hbin_hold`, which looks at the file's name again under its lock, and `hbin_commit` with `hbin_flip`: pages, then the rows and the tree nodes that lead to them, then the slot of the next generation. The index of the model is the whole tree: a save writes only the nodes that it changes, each is named by its digest, and the slot has the digest of what the save wrote |
| History `Empty` | `hbin_commit` with nothing to name, which publishes a new file |
| History `Stage`, `Relock`, `Rename` | `hbin_stage` and `hbin_swap` |
| History drop of a bad page | `hbin_reject` |
| Publish slots, guards and receipts | `reserve_publication`, `stream_generation`, `claim_publication`, `finish_publication`; a receipt expires after `QUEUE_NS` |
| Publish flight | the shared lock on `tmp/direct-*.lock` that a build hands to its publisher, `follow_flight` |
| Shared `over` | the request loop in `prepared_cli.hirsel`. Only recorded runs go on after a failure, and they share no check |

## Plans the compiler made

`proof_trace_plan` in `compiler/hirsel-compiler/tests/plan_trace_laws.hirsel` writes each of the 96
programs of `CompilerPlan` as source and plans it from the plan before, one edit at a time.
`TraceCompilerPlan` accepts the 96 builds only if a run of the model leaves out the same words with
the same number of observed and replayed bodies. The checker runs it on a [fresh
report](../gate/check/README.md#running-it-locally), and again with one word left out that `main`
reads, which must stop at that build.

The compiler sees less than the model in one place. It keeps the result of a call in a stack slot
and does not follow a constant word through it, so a caller that hands on one word of a callee's
result returns that word. `SlotConstants` says so. A result that is returned whole keeps its
constants (`return_laws.hirsel`).

The plan also visits a function whose result fits one or two registers, to leave out a constant that
every return gives. In these programs that is `aside`. `TraceCompilerPlan` takes its visit once in
each build, after the first visits of `f` and `g`. It accepts a replayed one only if neither the body
nor the words `f` had settled then have changed since the last build, and `aside` must return its
word.

The trace does not cover the image (`Lower` after the words are fixed), nor the saved rows of
`CompilerReuse`, `CompilerOutput` and `CompilerShared`.

## Found by the models

- A builder that waits until all its staged pages are present can be swept for ever. It writes each
  page once and looks again only under the lock, where nothing is swept.
- A root numbered by a count repeats a number after a root that could not be read. A builder that
  pinned the earlier one then replaces a view it never saw, so the root is compared by digest.
- Two builds that write one output can leave the image of one beside the evidence of the other after
  both have finished. A consumer refuses the pair, and the next build must notice it.
- A fact read over the whole module of a joint check is about every program of the run. A program
  whose own tests serve no stream was given a scheduler because another program's test serves one.
  The drop code of an erased value has a case for each payload that another program's test erases.
  Each fact that shapes a program must come from what its own tests reach (`Beside`).
- `CompilerPlan` once saved only what the last visit to a function saw, when the compiler saved the
  first. The trace showed it: the compiler replayed a first visit for which the model had no row that
  fits. Both now save every visit.
- A held state is about one module. If the run went on after a refused program, a later one could
  leave its own module there (`Continue`, which needs four programs).
- A compacted history was renamed into place before its pages were on disk, so a power cut could
  leave no history at all. The copy is now synced first (`Unsynced`).
- `hbin_reject` emptied the history for every target when one page was bad (`Wipe`). It now looks at
  the page again under the lock (`Blind`) and drops only what names it.
- Saves are not synced, so a power cut can take the history if two of them were made since the disk
  last caught up (`Forgotten`). The next build then starts from nothing.
- Between a build that ends and the publisher that takes over its flight, another build can find no
  flight and do the work again (`Repeated`). It costs time only. A build now waits a short while for
  a queued save of the same executable, so this is left to a publisher that is slow or gone.

## Not modelled

Two different contents under one digest, more than two builders at once, a change of compiler rules
or target between builds (both are part of every key), reuse across different evidence bundles, and
the contents of a body: values stand for what a pass computes. A correct key does not show that the
pass that made the result was correct. `CompilerShared` states the rule for facts of other tests,
not that every fact the compiler reads follows it.

## Running

With the `proofs_check` helper from the [checker's README](../gate/check/README.md#running-it-locally),
from the checkout root:

```bash
proofs_check compiler-reuse --workers 2
proofs_check compiler-reuse --module CompilerReuse
proofs_check lean --module CheckedIR
```
