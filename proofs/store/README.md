# Store retention models

Model-checked specifications of Hirsel Store retention (`core/programs/store/STORE-SPEC.md`), and
the executable models STORE-SPEC §3.9 cites (`models/`, Hirsel laws). The TLC checks are opt-in, not part of pre-push:

```sh
proofs_check store                # everything, about 17 minutes on 8 workers
proofs_check store --save-traces  # also rewrite traces/ from the known holes
proofs_check store --deep         # also the fork and export-lease baselines (the fork bound runs about 25 min)
(cd proofs/store/models && hirsel test . --all)   # the §3.9 models, about 25 s
proofs_check store --trace-only   # retention traces alone
```

TLC is the TLA+ `tla2tools.jar` built from tlaplus 5073dc59 plus `CommunityModules-deps.jar` under `~/.local/opt/fleet-formal`
(or `$FORMAL_TOOLS`), as for `proofs/fleet`; nothing is vendored here. `proofs/gate/check/host.hirsel`
pins both by sha256 and the checker refuses any other jar; `formal-proofs.yml` downloads them. The
checker is `proofs/gate/check` (its README defines `proofs_check`). `--module M` runs one module's
checks and `--list` names them all.
Linux CI runs each `proofs-tla` cell (`proofs/gate`) when its verification inputs
change since the tested base; a Linux full run covers every cell. The four largest
StoreRetention baselines are cells of their own
(`StoreRetention-count3157`, `-v2164`, `-build`, `-tail`, `own_cell` in `proofs/gate/check/store.hirsel`), so no
Linux CI cell runs past the 34 min of count3157. The `--deep` baselines are the cells
`StoreRetention-deep` (360 min timeout) and `StoreStreamPark-deep` (240 min), which only Linux full runs. A surviving mutant or an
unreached witness is red.

**Standing rule (STORE-SPEC §3.9).** A STORE-SPEC revision that touches retention (the probe,
deadlists and Tiered-idle cuts, promotion, leases, export and catch-up, the reclaim horizon, retirement, the
cut's staging (TEND-5) or the janitor) updates these models to the new text and passes `proofs_check store` before an
implementation lane starts.

## Artifacts

| File | What it checks |
|---|---|
| `StoreRetention.tla` | Tiered pack retention: commits, cuts and their publication, pins and forks, Snapshots and their leases, the candidate queue, Tiered-idle cuts, the compaction probe, promotion of a historical Snapshot, demotion Tiered → Memory, AP16 Remove, the export lease and its copy, a projector image carried as a Snapshot's tail base (`WithTail`), crash and reopen between any two steps. |
| `StoreCatchUp.tla` | Export catch-up and install over a Tiered index across a demotion and a rebuild (§3.5a, §13.10a, §13.7 D-D7-5), the holder's own replay and fold, and recovery of a commit prefix at or past the last acknowledged ticket. |
| `StoreJanitor.tla` | Host-stream retirement: the §12.11.8 release rule that lets `low` pass a batch. |
| `StoreHold.tla` | Publication holds and their export (`docs/spec/launch.md` CAC-4): retain and release cuts, member counts across two holds that share a member, an export reading its Snapshot member by member, collection, and a crash that loses an unsynced commit or an answer. The export's own writes and part order are not modelled; the Store's cut sweep covers them. |
| `StoreStreamPark.tla` | One attached Place on one host stream: the ack rule, a claim's hold, scan and H, unhold and the removal rules (a) to (f), election, the terminal fence and the no-hold claim (§12.11.4 to §12.11.7), with the idle park and park wake (§12.11.16). See "Idle park" below. |
| `StoreInPlace.tla` | The writer's in-place page edit (AP6, AP10) beside held Snapshots, non-owning head directory bindings, the tended cut (AP16, TEND-5: a pin, plan quanta between commits, one publish), backpressure (TEND-6), journal retirement, crash and recovery. See "In-place edit" and "The tended cut" below. |
| `StoreFollowerCapture.tla` | Directory (log@1) follower capture retention (§13.5 "Followers"): a follower process's capture of a MANIFEST identity, its Cold reads through a cache or a pack open, the witness at the waiting boundary, O1 on a changed generation, against a writer whose rename and directory sync are separate steps, AP16 Remove and out-of-band damage. |
| `StoreBucketFollower.tla` | Conditional checkpoint publication, retained and leased closures, and Cold reads across observed MARK eviction (§§12.5–12.6, 13.5). |
| `StoreBucketResidency.tla` | A bound Bucket residency cycle using `StoreRetention.Cut` and the HEAD, MARK and read rules shared with the Follower in `StoreBucketCheckpoint.tla`. |
| `StoreHorizon.tla` | The reclaim horizon of a Bucket Place (§12.6 "The reclaim horizon", §12.3 "Retiring a Place with a window", §15.3 "A retired Place as a source"): policy revisions installed r + 1 over r, scoped Fleet time, the run and its selection, residuals of a shortened window, the base index trimmed by whole chunk, reclaim after the publish only, a claim, late DELETEs, and removal with a receipt before the terminal CAS and an erase gated on the end of every window. See "The reclaim horizon" below. |
| `StoreSequence.tla` | A collection rebuilt under a new id beside its writers: the cut that installs it keeps every live row, loses no issued sequence number, revives no erased row, and refuses writes through the old handle. |
| `StoreForkJournal.tla` | A live-head fork's journal durability, apart from checkpoint publication (`store-fork.hirsel` `fork_live`): prepare, send, sync, install and return, a crash between any two (a lost acknowledgement), reopen from the MANIFEST and the journal's durable prefix, cuts and `delete_branch`. See "Fork journal durability" below. |
| `StoreCommitPath.tla` | An acknowledged Directory write (§3.1 to §3.6, §11.12a TEND-5): commits beside the journal worker and a tended cut, segment creation and staging, the rotation's END syncs, the chain of checkpoint index files, both MANIFEST slots, removal, and recovery step by step, with a process death or a power cut between any two steps and one damaged frame or slot. See "Commit path" below. |
| `StoreHeadClaim.tla` | A standalone Bucket Place's head (§12.3): genesis, claim and advance as conditional PUTs that can be lost, land late or be sent twice, with opens that can die at any step. See "Bucket head claims" below. |
| `StorePurge.tla` | Directory reclamation (§15.6): cuts that move live values out of partly live packs and tables out of older index files, removal under pins and reader leases, and what `PurgeVerified` and `PurgeBlocked` promise about the bytes on disk, with a process death or a power cut between any two steps. See "Directory purge" below. |
| `StoreCapture.tla` | An online backup (§15.1, §15.2) from a Directory or a Bucket: the copy runs file by file, a Directory's index files included, while the writer commits and cuts, with a crash of either side. For a Bucket also a takeover, a retired Place and a restore that reads it with no lease. See "Backup and restore" below. |
| `StoreRestore.tla` | A writable restore into a Directory (§15.3 R1 to R5) or a Bucket: retries, two processes at once, and a process death or a power cut between any two steps. For a Bucket also lost replies, late and repeated creates, another attempt, and a Place given up. See "Backup and restore" below. |
| `StoreSecondStart.tla` | Several starts of one Place on one host and one stream (§12.11.4, §12.11.5): sealed tails read at their own epoch, and which acknowledgements stand. See "Second start on one host" below. |
| `StoreSnapshot.tla` | Snapshots held through checkpoints, compaction and pack removal, on a Directory and on a Bucket (§13.5): what a lease keeps, how it ends, and promotion to a pin. See "Held snapshots" below. |
| `StoreErase.tla` | The final erase of a retired Place, request by request (§12.3 "The end"), beside the janitor and creates that land late. `StoreHorizon` takes it as one step. See "The final erase" below. |
| `TraceStoreRetention.tla` | Trace validation: each row of a crash-sim retention trace is one `StoreRetention` action whose result equals what the sim observed, with every head's presence and reach at each publication (below). |
| `TraceStoreForkJournal.tla` | Trace validation of the crash sim's fork trace against `StoreForkJournal` (below). |
| `mutants.txt` | The seeded one-rule mutants and the invariant that must catch each. |
| `traces/` | TLC counterexamples for the v2.157 holes and the two park wake checks that read too little (`park-wake-*.txt`), written by `--save-traces`, and `idle-predicts-drain-f1.txt`, review 3177 F1's broken idle reading. `retention-trace-green.ndjson` is the crash sim's retention trace; `retention-trace-f1.ndjson` is the same trace hand-edited into F1's behaviour. `fork-trace-green.ndjson` is the crash sim's fork trace. |
| `models/` | The §3.9 executable models, Hirsel laws run by `hirsel test`. `journal.hirsel` and `cuts.hirsel`: journal, checkpoint, damage, activation and install cuts over the two mirrored MANIFEST slots, and idle-segment retirement (§3.4 step 8), each with one-rule mutants. `packs.hirsel`: v2.5 pack naming and crash cleanup. `refusal.hirsel`: v2.9 refused cut. `streams.hirsel`: v2.21 streams (laws A–H). `scope.hirsel`: v2.21 key scopes, AE4 (a)–(e). Each `*_laws.hirsel` checks that the rules hold and that each one-rule mutant breaks its named law. |
| `proofs/gate/check/store.hirsel` | Runs the retention traces, the baselines, the known holes and the mutants. A check passes only on its expected outcome: "No error has been found", or `Invariant <name> is violated` for the named invariant. |

## Rules under check

Each TLA+ module takes a `Rules` constant naming the reading of the spec it checks.

- **`StoreRetention`**
  - `v2157`: v2.157 as written. An idle step advances the cursor's row count, and a later reading probe resumes there ("Progress").
  - `v2157_restart`: the only other reading v2.157 admits. A reading probe restarts an idle-advanced cursor at row 0, which "Progress" forbids.
  - `v2164`: the current text (STORE-SPEC §13.6 "Tiered-idle cuts", with review 3177 F1–F3). Idle is decided over the installed **and added** queue rows of the generation the cut publishes (F1), so the drain's own cut is never idle. An idle cut reads nothing, never installs or moves a cursor, and takes every listed class-3/4 pack in sequence order, selected or not (F2): with budget 1 it retires the lowest-numbered listed pack whole and deletes that pack's lineage cells (F3). The drain is optional (`dr`: a refused allocation or the free budget), and a cut may drop its probe progress (`pg`: a refused allocation or the mandatory-only retry), which drops the idle step too. A live-head fork (`fork`, `unfork`) is a holder whose row's watermark files kills into holder cells, so cells exist in an idle generation when the child's head is Memory. Promotion copies a frame of a pack an idle cut retired through the Snapshot's lease. Only a crash or a reselection resets a cursor.
  - `count3157`: review 3157's alternative, which v2.161 lists under "Rejected" as sound but costlier. Idle progress is a count apart from the probe cursor, and the first non-idle cut restarts it at row 0, as a third allowed reset. Kept as a second passing baseline, so the rejection's "sound" stays checked.
- **`StoreCatchUp`**
  - `v2157`: as written. A step ships "the collection rows it changed": for a Tiered index that is X's new root. The child installs it under the overlay its replayed frames built.
  - `v2161`: the current text (v2.161, D-CU-1, as amended by v2.167, review 3177 F4; §3.5a "Advance" and "Replay", §13.10a "Catch-up"). v2.167's amendments match the model as it stands: `apply_steps` drops main's overlay share only (the model has one branch and no `FORK` in the tail), the round's diff skips superseded ids (the model ships a superseded index's entries only as step rows and diffs nothing), and a superseded id whose new root is not empty is `Drift` (the model's only superseding step, the demotion, installs the empty root). A demotion step carries X as a superseded id, and `apply_steps` drops the child's overlay of X and installs the empty root (D-D7-5). A build chunk ships its entries, which the child applies against their priors as replay applies a frame. The §13.7 premise is scoped to holder reopen and log@1 followers; the prepare child is the exception.
- **`StoreStreamPark`** (the wake check)
  - `lease_head`: the text as built (§12.11.16). The lease takes the park entry, then one head GET issued after it must return the entry's bytes. The register read is not a gate.
  - `head_lease`: the head GET comes before the lease. Fails.
  - `reg`: the lease, then a register body with no row for the Place admits the wake. Fails.
  - `reg_drop`: as `reg`, and the service voids the park entry whenever a register body shows it a row for the parked Place. Holds in the model; the text uses `lease_head`.

## Invariants

| Name | STORE-SPEC section | Claim |
|---|---|---|
| `RetainReachable` | §13.6 "The probe"; §13.5 step 2 "Resolution frees nothing"; §1.9 | Every frame a durable holder names (a head, a pin or fork, a queue row) is in a listed pack whose file exists, at the PACK_INDEX row that holds its stamp. Nothing reachable is retired or reused. |
| `SnapReadable` | §13.5 holder leases, "Tail bases are protected too"; AP16 Remove | An open, unexpired Snapshot's frames stay on disk, through its primary and its tail base alike, and promotion never reads a removed frame. |
| `ImageComplete` | §13.10a | Every pack the copied MANIFEST lists is in the export image. |
| `AckedDurable` | §1.9; §3.5 step 6 | An acknowledged pin survives every crash. |
| `IdleReachesNoFrame` | §13.6 "Tiered-idle cuts", I-TI | A Tiered-idle generation reaches no class-3/4 frame. |
| `ProbeClaim` | §13.6 "A probe across cuts" | No participating root of the published generation names a frame behind an unfinished probe's cursor. Probe state can be rebuilt after a crash or a partial probe, because no root depends on it. |
| `Progress` | §13.6 "Progress" | Only a crash or a `compact_ratio` reselection resets a cursor. `count3157` adds its idle reset. |
| `CellsListed` | §13.6 "Probe completion and retirement"; "A Tiered-idle cut decides whole packs"; §13.6a T8 step 7 | No lineage cell names a pack that has left the list: a retiring cut, idle or reading, deletes the pack's cells (review 3177 F3). |
| `IdleProgress` | §13.6 "Progress" | A Tiered-idle cut that keeps its progress and lists a class-3/4 pack retires at least one, selected or not (review 3177 F2). |
| `LiveCoversCells` | §13.6 "Deadlist cells", "Filing a kill", "Dropping"; §13.10a "Hot Tiered builds" | Every cell's frame, and every Cold frame a branch head or the build pin names, is still in `live` ("The build pin" below). |
| `NoFalseCorrupt` | §3.5a "Replay"; §13.10a | A catch-up round never refuses a valid store as `Corrupt`. |
| `InstallExact` | §3.5a; §13.10a (the demotion floor) | A caught-up child holds exactly OLD's X, X's state and the row. No frame below a demotion survives it, and none above it is missed. |
| `BackfillNoneEmpty` | §1.2 index states; L68 (g) | `Backfilling(None)` holds no entry, at OLD and in the child. |
| `HolderNoCorrupt` | §13.7; L68 (f) | OLD's own replay and fold never refuse a valid store. |
| `RecoveredPrefix` | §1.9; §3.4 | A recovered state follows a real commit prefix at or past the last acknowledged durable ticket. |
| `SupersedePremise` | §13.7 "No epoch is needed" | "No live journal frame predates a supersession." v2.157 states it of every replay. v2.161 scopes it to holder reopen and log@1 followers, where it holds by construction, so it is checked only under `v2157`. |
| `NoReclaimedRead` | §13.5 "Followers", Decide a Cold read | No Cold-dependent read returns a value from a captured generation that a durable MANIFEST had already replaced when the read began, warm hits included. |
| `NoFalseReclaim` | §13.5 "Followers", Ordering | `Reclaimed(G)` names a newer generation that is durable then and in every later state, so a missing pack at the captured generation, or a successor seen only before the directory barrier, is never reported as Reclaimed. |
| `NoFalseAbsent` | §13.5 "Followers", Decide a Cold read | `Corrupt(Absent)` only for a pack that was damaged, never for one AP16 removed after a newer durable generation: the witness is taken after the pack open. |
| `CaptureDurable` | §13.5 "Followers", Capture; §3.3b O1 | A follower captures only a durable MANIFEST. |
| `FloorDurable` | §13.5 "Followers", Ordering | The follower's floor is never above the durable generation. |
| `AcquiredWhole` | CAC-4 | An open export's Snapshot has its hold and every member, because the hold row and the Snapshot are one read. |
| `ExportReads` | CAC-4 | An acquired export never misses a member, whatever is released or collected meanwhile. |
| `ReleasedStaysGone` | CAC-4 | No later version resolves a released reference, after recovery and after a new hold on the same root included. |
| `HeldKept` | CAC-4 | Every live hold's members are stored, in the owner's version and in the one recovery opens, and each member counts its holds. |
| `HeadBatchesKept` | §12.11.8 Invariants and the release rule | No batch a Place's head contains (`live` or `sealed`) is below `low`. |
| `AckedDurable` (`StoreStreamPark`) | §12.11.4 Lemma 1; §12.11.5 Lemma 2; §12.11.16 Lemma 3 | Every frame acked `Ok` is in the history the Place's head names: its settled part, its sealed tails through their cutoffs, and its live tail. |
| `ClaimVisible` | §12.11.4 ack rule; §12.11.16 "The check is the head" | While the service serves an open Place at an epoch below its head's, the register holds a row for that epoch. It fails for a wake admitted on the register body. |
| `HoldStands` | §12.11.6 removal rules, M1 | A Held row stands while its claimant's H can still apply on this incarnation. |
| `ParkedIdle` | §12.11.16 "Park", Drain | While a parked Place's head has the bytes its park entry names, its slot and its live tail are empty. |
| `NoStray` | §12.11.16 Lemma 3 (i) | An open holder's state covers the history its head names, a batch create that may still land included. |
| `SnapshotStable` | AP10; §4 "What a reader can observe" | A held Snapshot reads the state of the version it was sealed for, whatever the writer applies afterwards. |
| `StampFunctional` | AP6 | A stamp names one content: among the pages a holder reaches, and between such a page and the record a cut wrote under its stamp. |
| `CutComplete` | AP16; §1.9 | The installed cut and the journal above its watermark recover every journaled operation, and retirement never passes the watermark. |
| `AckedSurvives` (`StoreForkJournal`) | §1.9; §3.5 | A fork that returned success is a head of the store after every crash and reopen. |
| `AckedDurable` (`StoreForkJournal`) | §1.9; §3.6 | Success is reported only for a durable fork: every acknowledged child is in the MANIFEST or in the journal's synced prefix, never only in unsynced frames. |
| `UniqueHeads` | §1.9; §11.13 | No two heads share a name or a branch id, and the next branch id is past every id a head or a replayable journal frame holds. |
| `AckedSurvives` (`StoreCommitPath`) | §3.6; L3 | A commit that was acknowledged, or that an earlier open served, is in every later open, also when one MANIFEST slot is lost. |
| `PrefixOnly` | §3.3 | An open serves a prefix of what the crashed writer had committed. |
| `CutCovered` | AP16 step 4; §3.5 | A cut publishes only over acknowledged commits, a covered segment whose END is durable, and a following segment whose HEADER, END and names are durable. |
| `AnswerSurvives` | §3.2; §11.12 | A call that returned with a cut's generation finds that generation, or a later one, after a crash. |
| `NoFalseCorrupt` | §3.4 | No crash makes an open refuse. Only a damaged frame may; one lost slot may not. At every step each index file that either MANIFEST slot or the running writer names has a durable name. |
| `DamageRefused` | §3.4, the residual | After a process death, an acknowledged frame that has gone bad is refused, never dropped as a torn tail. |
| `LossBounded` | §3.4, the residual | Unless a power cut tore END, a damaged frame costs at most the `end_groups` acknowledged groups past the synced END. |
| `AckedInHead` (`StoreHeadClaim`) | §12.3 Q5 "Safety"; L3 | An acknowledged entry is in the history of every later head. |
| `HistoryKept` | §12.3 steps 4 and 5 | A head write extends the history of the head it replaces. |
| `EpochOwned` | §12.3 step 5, "ClaimAuth" | One holder writes at one epoch, epochs never go back, and two open stores never share one. |
| `DeposesItsPair` | §12.3 "The pair check" | A claim replaces only the (epoch, holder) its first GET returned. |
| `LostIsLost` | §12.3 steps 5 and 6 | After `Lost`, another holder has the store. The open's own claim never applied, or a later claim replaced it before its CLAIM entry was acknowledged. |
| `OpenRecorded` | §12.3 step 6 | An open store has its CLAIM entry in the history. |
| `FreshReads` | §12.3 `fresh_snapshot` | A fresh read has every entry acknowledged before its GET. |
| `SlotsUsable` (`StorePurge`) | §15.6; §3.4 | At every step either MANIFEST slot opens the store: its packs are synced and hold every value the head and the pin read, its listed index files are synced and hold a table for each pack, and its journal gives the current rows. |
| `LeaseReadable` | §15.6 | A reader's files stay until it releases them. |
| `CertHolds` | §15.6 | After `PurgeVerified` no file holds a value the current rows don't, and a scoped `PurgeBlocked` leaves only the named holds' values. A table counts as its pack's values, and no listed index file holds a removed pack's table. A power cut brings none back. |
| `ImageIsPoint` (`StoreCapture`) | §15.1, §15.2 | A stamped image holds exactly the state at the moment the lease was taken, whatever ran during the copy. From a Directory it also holds exactly the index files that MANIFEST lists, and so a table for each of its packs. |
| `CaptureReads` | §15.1 | Every file the copy still needs exists. A Bucket backup can miss one only after another holder took the Place, and a read with no lease can always miss one; both then fail or start over. |
| `MissingMoved` | §15.2 | A read of a Place with no lease misses an object only if the head moved or the Place is retired, so NotFound under an unmoved head is damage. |
| `PointDurable` | §15.1 | The source still has the captured point after any crash. |
| `OpenWhole` (`StoreRestore`) | §15.3 R3 to R5 | An ordinary open of the target finds no Store or a whole one, also after a power cut. |
| `OneChild` | §15.3 R3 | Every success of one attempt names the same child. |
| `DoneStays` | §15.3 R5 | After a success the child opens, also after a power cut. |
| `HeadWhole` (`StoreRestore`) | §15.3; §12.2 | A restored Place's first `head` names a MANIFEST and packs that are all there and whole, whatever create lands late. |
| `BucketDone` | §15.3 | A success names a child of its own attempt that `head` held, and only a tombstone replaces that child. |
| `Resumable` | §15.3 | Until `head` is there, every object in the prefix belongs to the child the reservation names, so a retry can go on. |
| `AckedKept` (`StoreSecondStart`) | §12.11.4 | An acknowledged frame is in the history every reader recovers. |
| `FencedGone` | §12.11.4, §12.11.5 | A frame reported `Fenced` never enters the history, whatever still lands. |
| `StateIsHistory` | §12.11.5 | The newest start's state is exactly the history plus its own waiting frames. |
| `HeldReads` (`StoreSnapshot`) | §13.5 | While its lease is live, a Snapshot can read every value it was captured with, its tail base's included. |
| `ReadTruth` | §13.5 | A read whose lease ended answers `Reclaimed`. It never reports a removed pack as damage. |
| `RootsListed` | §13.5, §13.6 | The head and the pin live in packs the current MANIFEST lists. |
| `NothingEarly` (`StoreErase`) | §12.3 "The end" | Nothing is deleted before the window ends, by a finish or by the janitor. |
| `CanFinish` | §12.3 | A finish that stopped at any point can still be done: its check is in the head, or the proof it needs is still stored. |
| `DoneClean` | §12.3 | A finish that answers leaves only the head and what landed late. |
| `JanitorFree` | §12.3, §12.2 | After that answer the janitor is never refused. |

## Results (bounds in `store.hirsel` `store_bounds`)

Counts are from one run with 8 workers unless a row says otherwise. The checker prints them and never asserts them.
The row marked † was run once by hand, before `Cut`'s drain could take the rows the same cut added
(§13.6a T8, "Retention traces" below), so its state count predates that change.

| Check | Outcome |
|---|---|
| `StoreRetention` v2164 (retention bounds) | no error; 424,196 distinct states, depth 21, about 26 min on 2 workers |
| `StoreRetention` v2164, fork row on, one key, no crash (`--deep`, `retention_fork`) | no error; 1,248,350 distinct states, depth 24, about 58 min |
| `StoreRetention` v2164, fork row on, one key, one crash, three stamps, three packs (run once by hand, not in the runner) † | no error; 3,662,469 distinct states, depth 26, about 60 min |
| `StoreRetention` v2164, fork row on, one key, one crash, two stamps, two packs (`retention_fork_crash`) | no error; 23,175 distinct states, depth 16, about 45 s on 2 workers. Witness `NoForkCrashDelete` reached at depth 5: a published fork, main's divergence, a crash and reopen with the child durable, then the child's deletion |
| `StoreRetention` v2164, export lease on (`--deep`) | no error; 3,089,058 distinct states, depth 23, about 98 min |
| `StoreRetention` v2164, build pin on (`retention_build`) | no error; 310,203 distinct states, depth 21, about 16 min on 2 workers |
| `StoreRetention` v2164, tail base on (`retention_tail`) | no error; 270,388 distinct states, depth 22, about 6 min on 2 workers |
| `StoreRetention` count3157 (3157's rejected rule) | no error; 610,802 distinct states, depth 22, about 34 min on 2 workers |
| `StoreForkJournal` (`fork_journal`: two names, ids up to 3, two crashes, stepped cuts) | no error; 2,475 distinct states, under 1 s on 8 workers |
| `StoreCommitPath` (`commit_path`: four commits, groups of two, END synced after every group, four segments, two generations, two crashes, one damaged frame or slot) | no error; 22,282,334 distinct states, depth 69, 5 min 37 s on 6 workers. Its 12 witnesses are reached and its 24 mutants caught |
| `StoreHeadClaim` (`head_claim`: three opens, each writing only its CLAIM entry) | no error; 752,311 distinct states, depth 30, 15 s on 2 workers |
| `StoreHeadClaim` (`head_claim_writes`: two opens, three more writes) | no error; 63,975 distinct states, depth 37, 2 s on 2 workers. The module's 9 mutants are caught and its 6 witnesses reached, each in under 3 s |
| `StorePurge` (`purge`: two values, one pin, one lease, seven files, one crash) | no error; 17,237,086 distinct states, depth 54, 8 min 15 s on 2 workers. Its witnesses are reached. All 10 mutants were caught with the index chain enabled |
| `StoreCapture` (`capture`: three frames, two cuts, one crash) | no error; 2,680,227 distinct states, depth 24, 38 s on 2 workers. Its witnesses are reached. All 12 Directory and Bucket mutants were caught |
| `StoreCapture` (`capture_bucket`: two frames, two cuts, one crash) | no error; 1,755,296 distinct states, depth 24. Its 6 mutants are caught and its 6 witnesses reached |
| `StoreRestore` (`restore`: two processes, two packs, two crashes) | no error; 572 distinct states, depth 17. Its 6 mutants are caught and its 5 witnesses reached |
| `StoreRestore` (`restore_bucket`: two processes on one attempt, two packs, one retry) | no error; 1,140,527 distinct states, depth 42 |
| `StoreRestore` (`restore_bucket_other`: the same with two attempts) | no error; 1,282,308 distinct states, depth 41. The 8 Bucket mutants are caught and the 6 Bucket witnesses reached |
| `StoreSecondStart` (`second_start`: three starts, three frames, three batches, one cut) | no error; 255,340 distinct states, depth 25, 4 s on 2 workers. Its 6 mutants are caught and its 6 witnesses reached |
| `StoreSnapshot` (`snapshot`: a Bucket; two keys, two stamps, three cuts, two Snapshots, one leased generation) | no error; 1,178,744 distinct states, depth 19, 24 s on 2 workers. The module's 8 mutants are caught and its 6 witnesses reached |
| `StoreSnapshot` (`snapshot_directory`: two keys, three stamps, four cuts, one Snapshot) | no error; 1,316,679 distinct states, depth 20, 23 s on 2 workers |
| `StoreErase` (`erase`: two finishes, the janitor, two late creates) | no error; 8,525 distinct states, depth 26, 1 s. Its 6 mutants are caught and its 6 witnesses reached |
| `StoreRetention` v2157 | `RetainReachable` violated: the 3160 hole (`traces/tiered-idle-v2157.txt`) |
| `StoreRetention` v2157_restart | `Progress` violated (`traces/tiered-idle-v2157-restart.txt`) |
| `StoreCatchUp` v2161 | no error; 577,192 distinct states, depth 15, about 7 s |
| `StoreCatchUp` v2157 | `SupersedePremise`, `NoFalseCorrupt` and `BackfillNoneEmpty` violated: 3150 F1 (`traces/catchup-f1-*.txt`) |
| `StoreJanitor` | no error; 229,799 distinct states, depth 19, 2 s |
| `StoreHold` (`hold`: two closures sharing a member, two live holds, six versions, one export, one crash) | no error; 402,508 distinct states, depth 23, 7 s on 2 workers. Its 4 mutants are caught and its 2 witnesses reached, each in under 3 s |
| `StoreStreamPark` lease_head, no park (`stream`) | no error; 38,580 distinct states, depth 24, 2 s on 2 workers |
| `StoreStreamPark` lease_head (`park`: three frames, two claimants, one election, one park) | no error; 6,509,488 distinct states, depth 35, about 2 min on 2 workers |
| `StoreStreamPark` lease_head, two parks and two unhold settles (`--deep`, `park_twice`) | no error; 26,340,042 distinct states, depth 40, about 8 min on 2 workers |
| `StoreStreamPark` reg_drop (`park_one`) | no error; 150,977 distinct states, depth 28, 4 s |
| `StoreStreamPark` reg | `AckedDurable` violated in 15 states (`traces/park-wake-register-only.txt`); `ClaimVisible` is violated too (run by hand) |
| `StoreStreamPark` head_lease | `AckedDurable` violated in 15 states (`traces/park-wake-head-before-lease.txt`) |
| `StoreStreamPark` mutants and witnesses | 8 of 8 caught and 13 of 13 reached, each in under 3 s on 2 workers |
| `StoreRetention` tend (`tend`: one key, two packs, one crash) | no error; 186,940 distinct states, depth 30, about 85 s on 2 workers. At three packs (run once by hand): no error, 3,797,879 distinct states, about 20 min |
| `StoreRetention` Lane H in-place (`retention_inplace`, `retention_inplace_tend`: one key, four stamps, two packs, one crash, `WithInPlace = TRUE`) | no error; 180,615 distinct states (`v2164`, depth 22, ~5 min on 2 workers) and 1,216,419 distinct states (`tend`, depth 33, ~8 min on 2 workers); 4 of 4 mutants caught (`inplace_ignores_snap`, `inplace_keeps_stamp`, `inplace_edits_cold`, `inplace_ignores_tend`) and 4 of 4 witnesses reached (`NoHotInPlace`, `NoHotCowOnSnap`, `NoHotInPlaceThenCut`, `NoHotCowOnTend`) in under 1 s each |
| `StoreInPlace` (`inplace`: two slots, three operations, two Snapshots, one crash, lazy cold leaves, stepped hydration, `WorkRetire` dir-sync barrier), with `CutPublishes` under weak fairness of `tend` and recovery | no error; 95,897 distinct states, about 12 s on 8 workers. Its 10 mutants are each caught by the named invariant in under 2 s |
| `StoreHorizon` lengthen (`horizon`: 4 ticks, 4 bases, 1 claim, revisions of 1 then 3 days, `retain` 1, 2 rows a chunk) | no error; 771,865 distinct states, depth 15, about 26 s on 2 workers |
| `StoreHorizon` shorten (`horizon_shorten`: 3 then 1 days) | no error; 767,617 distinct states, depth 15, about 28 s |
| `StoreHorizon` with `retain` 2 (`horizon_count`) | no error; 346,734 distinct states, depth 14, about 13 s |
| `StoreHorizon` removal (`horizon_retire`: 3 bases, revisions of 1 then 2 days, a removal, pool home) | no error; 15,682,993 distinct states, depth 22, about 6 min on 2 workers |
| `StoreHorizon` removal across three revisions (`horizon_retire3`: 2 bases, 1, 3 then 1 days, own home) | no error; 1,865,098 distinct states, depth 20, about 32 s on 2 workers |
| `StoreHorizon` mutants and witnesses | 14 of 14 caught, each in under 25 s, and 9 of 9 reached, each in under 3 s |
| `StoreSequence` (`sequence`) | no error; 6,748 distinct states, depth 16 |
| Checkpoint changes (4 workers) | All 57 mutants caught and all 36 witnesses reached across `StoreCapture`, `StoreCommitPath`, `StoreDirectPack`, `StoreForkJournal`, `StoreInPlace` and `StorePurge` |
| Earlier full run of mutants | 163 of 163 caught (21 `StoreRetention` including the four in-place mutants above, 14 each `StoreHorizon`, `StoreRestore` and `StoreCommitPath`, 12 `StoreCapture`, 10 each `StorePurge` and `StoreInPlace`, 9 `StoreHeadClaim`, 8 each `StoreSnapshot` and `StoreStreamPark`, 6 each `StoreSecondStart`, `StoreErase` and `StoreSequence`, 5 each `StoreBucketFollower` and `StoreDirectPack`, 4 each `StoreCatchUp` and `StoreFollowerCapture`, 3 `StoreForkJournal`, 2 each `StoreDirectReplay` and `StoreJanitor`), each in under 5 s (`StoreHorizon`'s in under 25 s); `idle_predicts_drain` is the broken idle-drain reading (`traces/idle-predicts-drain-f1.txt`) |
| Earlier full run of reachability witnesses | 129 of 129 reached, each in under 8 s: 6 each on `StoreCommitPath` and `StoreHeadClaim`, 5 on `StorePurge`, 10 on `StoreCapture`, 11 on `StoreRestore`, 6 each on `StoreSecondStart`, `StoreSnapshot` and `StoreErase`, 13 on `StoreStreamPark`, 9 on `StoreHorizon`, 11 on `retention_fork`, 4 on `retention_inplace` / `retention_inplace_tend` above, 3 on `retention_build` (a build cut's probe moves U, the graft leaves a pin frame out, a holder-free cut drops an orphan pin), 2 on `retention_tail` (an image-only pack retires under a live capture, and its file goes after expiry), 3 on `tend`, 1 on `retention_fork_crash` and 5 on `fork_journal` (above), and the replay, bucket, follower-capture and direct pack witnesses. The six for index files are reached too: `NoIndexOrphan` and `NoIndexGone` on `StoreCommitPath`, `NoChain`, `NoPartMoved` and `NoDeadTable` on `StorePurge`, `NoIndexLeased` on `StoreCapture`, all six in 29 s together |
| §3.9 models (`models/`) | 40 of 40 laws pass, about 30 s |
| Whole default run | 2,020 s on 2026-11-30 (shared host; the two retention baselines are most of it). Hosted CI splits it into one cell per module |

**The Tiered-idle hole (v2157).** A plain cut writes pack P1 with two frames. Overwrite the second row, then capture Snapshot S.
A Tiered → Memory cut hands the head's Cold root to the queue. A cut pins S (promotion copies S's
unflushed row into pack P2) and drains the queue. Unpin S, selecting P1 for a probe: the published generation has no Tiered holder, no
queue row, so it is Tiered-idle, and the probe step advances P1's cursor one row
without reading it. Pin S again. Promotion keeps frame (P1, row 1) in place: a PagePtr carries an
offset and no PACK_INDEX row, and an idle step never learns the cursor's offset. The probe then
resumes at row 2 and finishes P1 at that same cut, which retires P1 while the new pin still names row 1. This is the
3160 mechanism.

**3150 F1 (catch-up v2157).** OLD begins an export, then writes r a→b (X: delete a, insert b),
which the child replays into its overlay. A demotion follows (a step), then r b→a with no X op
(the builder is behind r). A build chunk inserts a (a step), and r a→b follows again (delete a, insert b).
At the demotion the child installs the empty root under its overlay, and at the chunk the chunk's
root {a} under the same overlay, whose delete of a hides the new entry. The last frame's delete of a
then fails its prior check: `Corrupt(Malformed)` on a valid store. In the shortest stale-index
trace, r a→c is written before the export, so the child begins with it as an overlay. A
demotion's step installs the empty root under that overlay, leaving the child's X = {c} under
`Backfilling(None)`.
TLC runs with several workers, so `--save-traces` can write a different shortest trace on another
run.

## The build pin

§13.10a "Hot Tiered builds" adds a holder: an owner-3 `build` pin of fresh pages, never promoted, set by its own build cuts and grafted onto main by one `ReplaceMain` cut that drops it. `StoreRetention` models it under `WithBuild` (bound `retention_build`: one key of the built collection plus an untouched collection U, one crash; Snapshots are left out of this bound because the pin shares no page with main):
- **Ops.**
  - `BeginBuild` keeps the staging head's root of U. `BuildWrite` writes a target row as a Hot page with a writer stamp, and `BuildDrop` leaves a pin frame out of the working map (a replaced tail, a chain's intermediate collection or a scratch run). `BuildAbort` is any error return: it forgets the build and leaves a listed pin as an orphan. No commit, Snapshot or pin runs during a build, because the call holds `mut db`.
  - `build`: a cut whose only holder change sets the build pin to the working map, which is fresh stamps the cut emits plus a subset of the previous pin's frames (review 3228 F7). The build continues from the pin's tree as the cut published it, and the probe may relocate U and the pin's frames.
  - `graft`: one cut that sets main's collection to the working map (review 3228 F1), gives U main's current root (untouched, so judged against the staging head), drops the pin and queues the source's old Cold base as released roots. Pin frames the graft leaves out are in neither main nor a pin afterwards.
  - A crash forgets the build. A holder-free (`plain`) cut drops an orphan pin.
- **Invariants.** The existing ones, unchanged. A listed build pin is a Tiered holder, so no generation that lists one is Tiered-idle.
- **Mutants.** `build_unlisted` (3220's live `child_cut_tiered`) and `graft_stale_root` (review 3228 F3) are in `mutants.txt`, and RetainReachable catches each.
- **Release accounting.** `LiveCoversCells` (P6) states §13.6's accounting floor: every cell's frame is still in `live` ("Deadlist cells": a cell holds killed bytes in `live`'s unit that a holder may still reach), and so is every Cold frame a branch head or the build pin names ("Dropping": "if the parent's head still reaches it, it is in `live`"; §13.10a: the build pin shares no page with main and is never promoted, so it is not the historical pin of the under-count drift). Pins and the image are left out, because a promotion's copies and a pin landing behind filed kills are the spec's known under-counts ("What drifts"). It catches 3231's two mutants, `graft_queues_pin` (the graft queues the pin's frames as released) and `build_replace_frees_shared` (a `build` that replaces the pin releases every frame of the old pin, including those the new pin still names), both in `mutants.txt`. The model was wrong for the first: its drain filed a kill only for a frame no holder named, main's head included, so a queued frame main still named was never filed. §13.6 "Deferred frees" files every drained frame as an edge the dropping branch replaced, and only sharing with a pin or fork diverts it, so the drain now ignores main's head. The build pin and the image carry no watermark here, so a drained frame they share stays unfiled. The full runner found a second model error the invariant exposes: a cut whose probe relocated a head frame counted the old location as replaced, filed it as a kill, and a pin's cell then took it out of `live` at the `unpin` while the head still named it. `replaced` now compares the old head after the probe's move (§13.6 "Relocation moves cells": a frame the head matches moves, it is not killed). Retirement is unchanged: these are drift in `live` and the cells, not loss, and no other invariant sees them.
- **`StoreCatchUp.tla` is unchanged.** The build pin exists only inside a hot `Migrate`, and the publish's lease step is `Drift`, so no catch-up round replays a hot build.
- **Outside the model.** Hot pages and stamp counters are not modelled. So review 3228's F1 (a graft that drops the Hot tail) and F2 (split stamp counters) are L102 cases (`graft_installed_pin`, `plan_counter_rollback`), not mutants.
- **Not a model case: liveness.** An orphan rule keyed on `import` alone would keep a crashed build's pin listed forever. That is a liveness failure, and the models check only safety, so L102 (c) catches it instead.

## Idle park

STORE-SPEC §12.11.16 says that an idle stop of an attached Place parks it (close without the write that drops ATTACH) and that its next open on the same host is a wake with no write. `StoreStreamPark` is the first model of §12.11.4 to §12.11.7: before it, Lemma 1 and Lemma 2 had a written proof and the L90 laws, and `StoreJanitor` covered only §12.11.8's release rule. Its `stream` bound checks those sections with no park, and the five mutants on that bound are the rules Lemma 1 rests on.

- **The model.** One stream on host A, one Place, `MaxHold` claimants and `MaxInc` incarnations. A claimant stands for a rival host and for A's own janitor (A4): each claims the Place at its epoch and moves its head off the stream. A batch create is outstanding until it lands; a claimant's hold, scan and H are separate steps; a wake's lease and its reads are separate steps. The holder may die with no close and no park (`Drop`). `Elect(self)` is A's own restart or re-election, and `Elect` without it is another host's election over a service that runs on until its next register read.
- **Finding 1: the register does not carry the wake check** (`reg`). The serving holder itself removes a completed claim's row by rule (c), and a parked Place has nothing to latch. Trace: park, a rival's hold, the service reads the row, the rival's scan and H, the service sees the head above the epoch and removes the row, the wake leases a slot and reads a register with no row, the wake is admitted, commits, and the batch is acked. The acked frame is in no history the head names.
- **Finding 2: the head GET must follow the lease** (`head_lease`). With the GET first, the same claim completes and its row goes between the GET and the lease.
- **The rule that fixes both** (`lease_head`). From the lease on the service serves the Place, so the rule (c) removal of a claim that completes later latches it; a claim that completed earlier changed the head's bytes.
- **Mutants.** `park_before_drain` (a park completes over an undecided frame: `ParkedIdle`), `wake_ignores_inc` (a park entry survives a re-election: `AckedDurable`), `wake_keeps_entry` (a park entry admits a second wake after its holder died over a live tail: `NoStray`), and the five §12.11.4 to §12.11.6 rules (`ack_ignores_row`, `ack_without_reget`, `unhold_newer_token`, `unhold_without_settle`, `settle_same_bytes`).
- **Witnesses** (`Track = TRUE`, each `No…` violated): a woken Place's commit is acked; a rival's H applies on the parked bytes; a wake is refused; a wake is admitted under a Held row, and settles, is unheld by (a) and acked; rule (b) clears an abandoned row of a parked Place; a parked Place reopens under a later incarnation by the no-hold claim; a deposed service admits a wake; a sealed cutoff ends a stalled frame `Ok`; a claim completes between a wake's lease and its head GET; a second claim clears a dead claimant's row on a parked Place; rule (f) runs; a woken holder dies with frames in its live tail.
- **Outside the model.** One Place and one stream, so batches hold only its frames and the rival's stream is not modelled. The park and each settle are one action each, so a crash between a park's head writes, M6's sealed cursor, a refused cut and the `max_parked` bound are stated in §12.11.16 and not checked. Retirement and the Collecting election's pin rebuild are `StoreJanitor`'s and the text's. The service and its Place are one actor, and only its head read or its latch ends a frame, so the model can't show a Place that ends its own frames when a probe of reclaim, a reader or an idle check finds the moved head: §12.11.4 "A's own probes" rests on L90-H (iv). Two concurrent starts are one wake and one claimant. A claimant always moves `live` off the stream, so a second start on the same host, whose claim keeps `live` on the same incarnation while the woken start's slot is still served, is not checked: it is §12.11.5's claim against an open attached Place, which A4's janitor open (no slot served) does not cover, and L90-PK case (vi) is its executable check, with the rule that a tail is read at the epoch that wrote it. No head write happens at the parked pair, so the model does not tell a wake check on the head's bytes from one on its pair. A latch between a wake's lease and its admission ends the wake (witness `NoWakeLatched`). §12.11.16 "Checked and argued" lists what rests on the text. Only safety is checked.

## The reclaim horizon

`StoreHorizon.tla` models STORE-SPEC §12.6 "The reclaim horizon", §12.3 "Retiring a Place with a
window" and §15.3 "A retired Place as a source". Run it alone:
`proofs_check store --module StoreHorizon --workers 2`.

**What it models.** Fleet's clock and its policy revisions; two holders with one claim; a cut that
may install the next revision, record a scoped time, date the row of the base it supersedes, select
the run and trim the index; DELETEs that reach the service at any later time; and a removal: the
signed `Retirement`, candidates and their receipts, the terminal CAS, the pin, the designation, the
janitor entry, the sweep and a restore from a receipt. Under `PoolHome` the head records the tenant
pool "p" as its pack home, as a cut-founded child's does. The terminal CAS runs on a seat that
holds custody of one pool, "p" or another tenant's "q", under an erase claim that offers "p", "q"
or no pool. The runner refuses an offered pool its seat does not hold (`erase_seat`,
`seat_custody_owns`), and `terminal_install` admits a recorded pool only under that same offer
(`history_admit_home`). Either refusal is `Foreign` and changes nothing.

**The oracle reads nothing a holder recorded.** `Expiry(b)` is computed from Fleet's own revisions
(`decided`), the true Fleet time of each cut (`cutAt`) and which head version first installed each
revision. A base answers for the Fleet times from its own cut to the instant before its successor's,
and a state at time s is promised until s + D for every revision in force at s once a MANIFEST
installed it, and for a later revision decided while s was still inside a window.

| Invariant | Meaning |
|---|---|
| `WindowKept` | Nothing inside any decided policy's window is deleted, by a live reclaim, a late DELETE or an erase. |
| `RetainedMonotone`, `HorizonMonotone` | B's retained set lies within A's and B's new base (`B ⊆ A ∪ new`), so the oldest retained base never moves back. |
| `RunConsecutive` | The window is every base from `from` to the newest, so one stored position names it. |
| `HeadClosure`, `IndexComplete` | Every base the head retains is stored and is reachable through an index chunk the record still lists. |
| `TombstoneHasReceipt` | An installed tombstone has the receipt its pair names, holding the head it replaced. |
| `NoEarlyErase` | No erase before the receipt and the end of every window. |
| `RestoreExact` | A restore of a retired Place plans from the head the tombstone replaced. |
| `TombstoneCustody` | A tombstone keeps the head's recorded pack home, and over a pool only a seat holding custody of that pool installs it. Dropping the runner's custody check lets a seat of pool "q" install a tombstone over pool "p" at depth 5 (`horizon_retire`, checked red once, not kept as a mutant). |

**What the model found in the text.** (1) The erase window counts from the pin's `retired_at_ms`.
Counting from the `Retirement`'s `signed_at_ms` erases early, because the Place serves and cuts
between the signature and the terminal CAS (`gate_from_signed_time`). (2) The end Store derives from
the receipt is not enough: a longer revision Fleet decided and no MANIFEST installed still binds the
erase, so Fleet's own end is required (`erase_store_end_only`). (3) A base's index row must be dated
by a proof issued after the base was published. A row dated with the newest time the holder already
held puts the base before its own cut, and the anchor rule then drops the base that served at the
cutoff (`row_time_stale_proof`).

**What is abstracted.** A base is one unit: the model does not split it into entries, MANIFEST,
locator chunks and packs, so the neighbour rule that decides a single name (§12.6 "Reclaim under a
horizon") and the unnamed-debris sweep are covered by L58h's cases, not here. Time is whole days.
The selection rule is one tick more conservative than the promise, so a broken rule shows only
where two windows differ by two days or more (the bounds use 1 and 3). Signatures are a predicate:
`Issued` is what Fleet may sign, and `unscoped_time` and `fresh_time_old_days` are the holder
accepting more. Residual merging at a ninth entry, the 254-chunk bound and activation codes are
not modelled.

**What rests on argument only (30441 attack).** TLC checks none of these, and L58h's cases are their
only check once code exists:

- *Names do not return* (§12.6): that the bases reaching one name are consecutive. Every by-name
  delete under a horizon depends on it, and it is an obligation on every cut, supplied by the rules
  §12.6 lists (rising frontiers, chunk reuse only from the superseded locator, direct packs at the
  frontier, promotion copying a delisted frame). A cut over a HORIZON record checks its own
  candidate against the base it supersedes and fails closed, so a writer bug stops a cut instead of
  deleting under the window. The attack traced promotion, locator chunk reuse and direct packs
  through the text; a compaction hop or seed, an adopt, an activation's graft and a restore's
  founding cut are asserted from their rules, not traced.
- *The two deciding bases* of an expired row are retained ones. The model's retained set is always a
  suffix (`ret2` is the window, the newest `retain` and the new base), so it has no reader grant, no
  base retained below reclaimed rows, and no lower neighbour.
- *The debris sweep and the entries sweep* decide by the frontier of the base at the horizon.
- *Code names* (`code/<activation>/…`) and their reclaim by activation range.
- *The index below the chunk*: `Trim` drops whole chunks only, so the 16-row inline tail and a
  rewritten chunk dropping rows below the horizon and `reclaimed` are unmodelled. `IndexComplete`
  therefore says nothing about a row dropped from inside a chunk.
- *Store's end.* `erase_store_end_only` shows Fleet's end is needed. No mutant drops Store's end,
  and in the model Fleet's end alone is enough: Fleet knows every revision, and Store's end only
  rounds up. `finish_place_erase` → `WindowOpen` is a second gate against a wrong designation, which the
  model's controller never issues.
- *A crash between the receipt and the terminal CAS* is an interleaving (a stored receipt whose
  candidate never installs, superseded by a second candidate), not a crash action. The reverse
  order is `cas_before_receipt`.

## The tail base

§13.3 "The captured read roots" lets a Snapshot whose primary is Memory read a Tiered projector image as a tail base, and §13.5 "Tail bases are protected too" extends the Snapshot's lease to it. `StoreRetention` models it under `WithTail` (bound `retention_tail`: one key, three stamps, two packs, one crash; three packs did not finish in 25 minutes):
- **Ops.**
  - `image`: a cut that publishes main's live head as the projector's image pin `img`, a Tiered holder like a pin (§13.5 "Pinning the live head").
  - `unimage`: a cut that replaces or releases the image. Its frames lose their durable holder, so the probe may retire the image-only pack.
  - `Capture` also runs with a Memory head (after `toMemory`) while the image is held, and carries the image as the Snapshot's tail base. The lease covers the listed packs whenever the captured set reaches a Cold slot.
  - `Expire` ends the lease while the Snapshot is held. Its Cold reads then answer `Reclaimed(floor)`, and it cannot be promoted. `pin` promotes only a Tiered-primary, unexpired Snapshot.
- **Invariants.** `SnapReadable` covers the tail base as it covers the primary, for an unexpired Snapshot. A listed image is a Tiered holder, so no generation that lists one is Tiered-idle.
- **Witnesses.** `NoTailRetire` (an image-only pack leaves the list while a live Memory-primary capture still reaches it) and `NoTailReclaim` (its file is removed after the capture expires) must both be violated with `Track = TRUE`, so the case is not vacuous.
- **Mutant.** `tail_lease_ignored`: the lease is taken only when the primary reaches Cold slots (v2.176's reading). `SnapReadable` catches it at depth 9. The shortest trace needs no release: write, publish the image, demote, capture (Memory primary, image as tail base), a probe that relocates the image's frame and retires its pack, then open's removal of the file. The capture still holds its original shares, as §13.5 says.
- **Outside the model.** One branch, so the tail base is main's own image; other projectors and other branches' tails are not modelled. Re-execution, the pin map and the miss source (§13.3) are attempt state, not retention, and are law rows (§13.12 L106–L110), not model cases.

## Directory follower capture (STORE-SPEC §13.5 "Followers", text and build lane 3495)

`StoreFollowerCapture` is a sibling module, not part of `StoreRetention`: the follower is a separate process, a writer crash does not reset it, and a read is several steps the writer interleaves with. Bound `follower_capture`: three publishes, three packs, one crash, one erased pack.
- **Identity.** A MANIFEST is (generation, digest) and the digest is a publish counter, so after a lost rename the writer publishes the same generation number under another identity.
- **Writer.** `Cut(keep)` syncs its packs and renames MANIFEST; it either keeps the pack list (the pack survives the new generation) or lists one new pack. `WriterSync` is the cut's directory sync or the writer's O1 on restart. `Crash` is a power cut between rename and sync and keeps either MANIFEST. `Remove` unlinks only unlisted packs and only after the sync (AP16). `Erase` is damage to a listed pack of the current generation.
- **Follower.** A capture (any path, `follower_floor` included) reads MANIFEST, syncs the directory, and requires the same identity again. A capture may run while a read of an older capture is in flight; the read keeps its own capture `rc`, and the floor is shared. A read stages its value from the cache (the pin map, the pager cache and a projector image are one cache whose entries outlive reads) or from a pack open, which can observe NotFound. It then opens MANIFEST by name and decides: same identity releases the value or `Corrupt(Absent)`; a newer generation runs O1 (sync, which can fail with no floor, then the same identity again, else restart) and returns `Reclaimed(G)`; a known higher floor answers at once. Any other identity (same or lower generation, other digest) is an integrity fault; it is reachable only under `capture_skips_o1`, because a capture is durable and the durable generation never falls. The follower's sync changes the store's durable state.
- **Ghosts.** `start` (the durable generation when the read began), `hit`, `nf`, `lost` (the generation of a rename a crash dropped), `bySync` (the follower's own O1 made the successor durable), `gone` (packs `Erase` damaged) and `viaFloor` (the answer came from the floor). The protocol never reads them. `pre` (the identity matched at `Begin`) is read only by `witness_before_open`.
- **Linearization.** `NoReclaimedRead` compares with the durable generation when the read began. A cut that becomes durable while the read is in flight may order after the read's witness (§13.5 "Order"), so a value is allowed then.
- **Mutants.** `cache_skips_witness` (a cached hit releases without the witness) is caught by `NoReclaimedRead`. `reclaim_before_sync` (Reclaimed from a renamed MANIFEST before O1) is caught by `NoFalseReclaim` through the `durable` ghost: a power cut can still keep the old generation. `witness_before_open` (the witness reuses the identity compared before the pack open) is caught by `NoFalseAbsent`: a pack removed after a newer durable cut is reported Absent. `capture_skips_o1` (a capture confirms without its directory sync) is caught by `CaptureDurable`.
- **Witnesses.** One per §13.12 L66 case. `follower_laws`: a warm and a cold reader get `Reclaimed(G)` from their own witness while the pack survives in the durable generation (the warm hit is also `store_mixed_tail_laws`'s projector hit), and a read in flight across the follower's own catch-up gets `Reclaimed(G)`. `tiered_open_laws`: damage at the current g is `Corrupt(Absent)`, and a read that began at the durable g, then saw NotFound after G and Remove with no damage, is `Reclaimed(G)`. `follower_crash_laws`: a successor's rename is lost and the capture stays readable; the follower's O1 makes the successor durable; the crash kept the rename and the old capture is expired without the follower's sync; a failed O1 returns `Io`.
- **Outside the model.** A journal commit without a cut does not change MANIFEST and is not modelled. A cut refused before its rename equals no cut. A bad frame check in a present pack keeps its own fault. A Hot-only read takes no witness. One reader at a time (a second concurrent reader adds only interleavings of the same per-read rule) and one Cold source per read (a multi-capture operation checks each source). Holder leases and the writer-local Snapshot are `StoreRetention`'s.

## Bucket residency and independent Followers

The Follower bound has three checkpoint positions and two candidates at the middle position. Their epoch and position agree, but their digests and private packs differ. Each candidate creates a pack, locator, MANIFEST and checkpoint before CAS. A selected head keeps its predecessor in MARK. One pack is shared across all three positions. A Memory primary can still read through a Cold tail. A writer lease protects the first generation until expiry or process loss. A Follower's capture protects no remote key.

The baseline interleaves those publications with observations, capture assembly, one waiting read, a warm cache, one external pack loss, reclaim and one writer crash. It keeps the outstanding conditional request separate from the issuer's reply state. A lost reply can precede a competing CAS or a late application after the issuer exits. A read stages its result before delivery. On NotFound it takes a new checkpoint witness. Closure counts immutable creates and Store deletions separately from damage so that a lost live object can produce a corruption verdict. The model checks the class and coordinates of the published capture against its source tuple. It abstracts pack bytes, clock time and transport details.

The composed witness starts with one Memory row. `Cut("toTiered", …)` draws a stamp and seals the row. A writer Snapshot leases the pack, a pin cut persists its root, and a Follower captures that checkpoint. Each cut advances HEAD by CAS over the sealed candidate and keeps only its immediately preceding checkpoint in MARK (`retain = 1`). Demotion puts the old Cold reference in the queue, and that cut's optional drain is skipped (§13.6a T8 step 4), so the row waits. After observing that MARK, the older capture remains readable. The next cut drains the row and evicts the older checkpoint. The Follower observes the eviction and refuses the warm result while the pin still names its pack. The writer lease expires, the writer crashes and reopens, unpinning lets the idle probe retire the pack, and re-promotion draws a fresh stamp.

This is a bounded protocol trace. L62, L66, L68 and L70 specify the corresponding checks on the implementation.

## What is abstracted

- **One collection, small bounds.** `StoreRetention` has one Tiered collection of `NKeys` rows, one frame per row, a few stamps and packs, one crash. Pages, offsets, BLOB frames and the class-3/4 split are not modelled: a frame is a stamp at a PACK_INDEX row.
- **Budgets of 1.** `probe_budget` and `FreeBudget` are 1 row per cut, so a probe spans cuts, which is where both holes live. Larger budgets change only the step count.
- **Holders.** One pin name stands for every pin of a Snapshot (the import pin and `ImportPin` follow the same promotion and probe rules), and one live-head fork of main stands for the fork rows (its child's head is frozen at the fork). `StoreRetention` publishes a fork at the cut that creates it; the journaled interval before that cut is `StoreForkJournal`'s, and the fork trace checks the two together. One Snapshot at a time. Optional holders include the export lease (`WithExport`) and the hot build's owner-3 `build` pin (`WithBuild`, above).
- **Accounting.** `live` and the deadlists are advisory (D-ZL-1). The model keeps `live` and retires only by a finished probe or a Tiered-idle cut, so the mutant that retires on zero live shows why. Lineage cells are holder cells of main's chain, one per frame (`k` the holder watermark, the pack, the stamp), filed, dropped and relocated as §13.6 says; origin cells, `m` keys and byte counts are abstracted (a frame's stamp stands for its `m`). Fork ghost rows are abstracted: `unfork` removes the row with the child's head. Recount probes, `repair_cuts` and `compact_ratio` arithmetic are abstracted: any listed pack without a cursor may be selected at any cut.
- **Reachability witnesses.** `ev` records what the last cut did. Baselines keep only the tag `IdleProgress` reads, so it adds no states. The checker reruns with `Track = TRUE` and requires TLC to violate each `No…` witness in the module, so each new behaviour (an idle retirement, of an unselected pack, of a pack with a cursor, of a pack with cells; an idle generation with a holder and cells; a dropped idle step; the drain emptying the queue at a non-idle cut; a skipped drain; `unfork` queueing roots; a filed and a moved cell) occurs.
- **Cuts are atomic.** A cut is one action in §13.6a's order. A crash inside a cut is the state before the MANIFEST rename (§3.6), which equals no cut. The pre-rename durability steps are `models/journal.hirsel`'s and `models/refusal.hirsel`'s job.
- **Catch-up.** One row and one Many index, with priors reduced to "present" and "absent". A demotion and a build chunk are the only steps. Rounds apply everything not yet shipped. The pause, ROUND and PREPARED files, `apply_round`'s kept import and the account checks are abstracted. The child's install is checked as a state predicate whenever it is caught up.
- **Stream and park.** `StoreStreamPark` reads the register and the head atomically with the decision taken on them, except a batch create, a claim's steps and a wake's steps ("Idle park" above).
- **Janitor.** One stream and one Place. Elections, TERM, XINDEX and the forced settle are abstracted; a crash forgets the head summary and pins are rebuilt from durable state.
- **No liveness.** Only safety is checked. A GC liveness property (every delisted pack is eventually removed once its leases end) is not.

## Catch-up witnesses and trace

At the ordinary catch-up bounds, each witness ends at a successful `EndExport` with
a fully shipped log and the exact row, index and catalog state. One round must
supersede a nonempty child overlay. Another history must ship a build chunk from
Backfilling to Public. The third must crash with pending work under a lease, start
a new export, ship new work and install. The checker disables `Demote`, `Build` and
`Crash` in turn and requires the corresponding search to close without its witness.

The StoreCatchUp cell replays the archived `traces/catchup-trace-green.ndjson`.
For a fresh comparison, run the Directory law and check its report with the
[production trace commands](../gate/check/README.md#fresh-store-and-runner-traces).

The law reads the row, index state and Many entries from the copied child, from
the holder after each write, demotion and build, from the child after each round,
and from the installed store. `TraceSpec` applies the model actions and compares
their results with those observations. Reinstating the pre-demotion index entry
in the second round must stop replay at row five. The live schedule covers one
export. Crash and re-export are separate model evidence.

## Retention traces

`test_store_retention_trace` and `test_store_fork_retention_trace`
(`core/programs/store/store_retention_trace_laws.hirsel`) each run one fixed plan through the
Store crash sim (`store_crash_sim_laws.hirsel`) with its recorder on, and print one NDJSON row
per observed transition. The crash sim's own oracles (a)-(d) hold over both runs.

The green plan is one log@1 store: main goes Tiered,
takes 24 rows into one class-3 pack P, a Snapshot is captured, main goes Tiered → Memory with
`free_budget = 1`, cuts drain P's rows over four cuts while the Snapshot leases P, a
Tiered-idle cut retires P, the Snapshot is released, the next cut removes P's file, and a
crash and reopen follow. `compact_permille = 0`, so only the idle step can retire P.

The fork plan is a child's life: main goes Tiered and its 24 rows land in P1, a cut
publishes them, `fork` journals a live-head child f0 with no new generation, a crash and
reopen recover f0 from the journal alone, a cut publishes it, main rewrites every row and a
cut puts them in P2 (P1 is now reached by f0 only), a second crash and reopen keep f0, then
`delete_branch(f0)`. While main is Tiered no cut is Tiered-idle and probes are off, so P1 stays
listed; main then goes Tiered → Memory (`free_budget = 4096`, `probe_budget = 1`) and
Tiered-idle cuts retire P1, then P2, and remove their files.

| Row | Observed, where | Matched by |
|---|---|---|
| `write` | Main's head moved for the first time since the last cut or reopen row (later commits before the next cut add no row) | `Write(x)` of the model's one key |
| `cut` | After every cut (each checkpoint in `CS_CUT`, and any step whose call cut, such as `set_residency` or `delete_branch`): the installed generation's listed class-3/4 packs (`disk_state(db).pages.locations.packs`), the packs its deferred-free rows name (`l87_queue`), main's residency, the class-3/4 pack files in the store directory on the simulated disk, plus the ones the call removed, and the heads | `Cut(op, sel, dr, pg)` for some arguments, with `gen'.hres`, `gen'.listed`, the queue's packs, `files'` (present plus removed) and the heads equal to the row; a journaled fork is published by this cut (`op = "fork"` over the roots the fork row saw) |
| `fork` | A live head appeared with no new generation: its name, branch id and reach | Nothing in `StoreRetention`'s state: the trace spec's `jr` holds the child's roots, which must equal main's, until the next cut publishes them |
| `remove` | One per pack file a cut removed, from listing the store directory at the `std.sim.fs` boundary | `RemoveFile(p)`, apart from the cut |
| `capture` | `CS_CAPTURE` (and eviction from the held list as `drop`): the Snapshot's read inventory generation and its listed class-3/4 packs | `Capture` with `snap'.leased` equal to the row |
| `drop` | `CS_RELEASE`: the same for the released Snapshot | `DropSnap`, of a Snapshot leasing the row's packs |
| `reopen` | After a crash and a successful open: the installed lists, the files open left and the heads | `Crash`, with the installed lists, `files'` and the heads (a journaled child included) equal to the row |

**Heads at each publication.** Cut and reopen rows carry every live head in slot order
(main first) with the class-3/4 packs its traced table reaches, walked frame by frame from
the pack files (`compact_walk_from`), not read from the store's location records. A Memory
head's checkpoint image is not a class-3/4 pack and is left out. The trace spec requires main's
packs to equal the Cold packs of the model's head roots, the child to be present exactly when
the model's fork row is on, and its packs to equal the fork's Cold packs. So branch presence
and reachable packs are observed at every publication boundary.

The rows carry observations only, never the store's idle decision or what it retired: the
model's `Cut` decides from the observed generations whether a cut may retire a pack, so a
broken idle decision in the store cannot certify itself. The checker renumbers pack
sequence numbers 1..n in sequence order and writes the cfg (`NKeys = 1`, one `MaxPack` per
pack, one `MaxCrash` per reopen row, one stamp per write row; the queue is compared as the set
of packs it names, and the optional drain lets one key stand for P's many queued pages). Every
row is one model step, so a trace conforms iff TLC reports `TraceUnfinished` violated;
otherwise the search depth is the first row no action admits, and the runner prints it. It
also requires each trace to exercise its window. The green trace must show at least two cuts
draining a held pack, a cut retiring a leased pack, a removal after the drop and a reopen,
with one cut per generation. The fork trace must show a reopen recovering the child before
any cut publishes it, a cut where the child alone reaches a pack, a cut without the child
and a removal after the fork.

`retention-trace-f1.ndjson` is the green trace with the generation-6 cut (the first after
Tiered → Memory) retiring P while its queue still names P (review 3177 F1: the drain was predicted to empty the queue; it left P's
pages queued, and the Snapshot keeps the file, so reads stay green). The check refuses it at
that row, and the `idle_predicts_drain` model admits it, so the edit is F1's behaviour and not
a malformed trace. A removal is matched on its own: the runner also checks that the green
trace with P's removal moved before the drop is refused at the `remove` row.

The fork trace's negative control is made by the runner from the trace itself. At the first
cut where the child's only pack is one main does not reach (P1 at generation 6), that pack is
delisted and its file removed while the cut's heads still show the child reaching it. TLC
refuses exactly that cut row. With the head observations replaced by `TRUE` (the mapping before
heads were observed), the same edited cut is admitted and the trace is refused only at the
next reopen, which lists P1 again. So the reach observation is what pins the refusal to the
cut that dropped the pack.

The fork trace first met the model with two mismatches. Both were the model's, not the
store's. (1) A cut drained the rows it had just added: `delete_branch`'s released root and
the demotion's old root were queued and drained in the same cut with `free_budget = 4096`.
STORE-SPEC §13.6a T8 transfers the added rows (step 3) before the drain (step 4), but the
model drained installed rows only. `Cut`'s drain now takes any row of the candidate queue the
cut did not move, which only adds behaviour. (2) An idle cut with the default
`probe_budget = 65536` retired both packs at once, and `IdleTake` assumes a budget of 1, so
the fork plan sets `probe_budget = 1`. The trace then shows the lowest-numbered pack retiring
first.

The same fork trace is also checked against `StoreForkJournal` (below).

The last row of each trace holds `total`, the number of rows. Before it runs TLC, the
checker refuses a trace whose count is wrong or whose generations skip one, because TLC
accepts many of these traces with a row missing. `total` cannot show a row the test itself
never printed.

The [fresh StoreRetention check](../gate/check/README.md#fresh-store-and-runner-traces)
requires both `test_store_retention_trace` and `test_store_fork_retention_trace` to
execute successfully in the same run. A missing fork fails the check.
Removal is observed by listing the directory after
each call, so it is ordered against the call's publication only by the cut row that precedes it.

## Commit path

`StoreCommitPath` follows one Directory writer's commits to disk while a tended cut runs beside
them. The executable models run fixed scenarios. This model runs every order of the writer, the
journal worker and the cut, and lets a crash land between any two steps, recovery's own steps
included. `MaxCrash = 2` covers a crash during the recovery from another.

A process death keeps everything the page cache holds. A power cut keeps what was synced and, for
each unsynced name, write or END on its own, either outcome; END may also come back torn. One
settled frame or one MANIFEST slot may then go bad.

Between groups the worker may also write zeros past the last frame, and later groups land on them.

A pin only orders the rotation. Commits go on, and the worker starts the next segment once the
pinned commits are acknowledged. The cut writes its index file meanwhile and publishes only after
both. `CutCovered` states that rule directly, and four mutants break it: a publish that waits for
neither or for the acknowledgements alone, a rotation that starts beside a group in flight, and a
later frame that overtakes the rotation.

The worker may stage the next segment: `Stage` creates its two empty files and `SyncStaged` makes
their names durable. A rotation onto them writes the HEADER and END and lets groups go on, while
`Settle` syncs the old END and then the new one. The cut hears of the rotation only after both. Three
mutants break this: a publish before the old END is settled (`publish_before_settled`, caught by
`CutCovered`), groups in a staged segment whose names are not durable (`rotate_onto_unsynced`,
`AckedSurvives`), and a second successor staged beyond an empty one (`stages_two_ahead`,
`NoFalseCorrupt`).

The checkpoint index is a chain of files. The run starts with two of them, from earlier checkpoints.
A cut writes a third and moves any choice of the older tables into it, so either old file, both or
neither leaves. `NoFalseCorrupt` includes `IndexHeld`, which catches these wrong orders:

- the first slot replaced before the directory sync that makes the new file's name durable;
- an old index file removed before both slots name the new directory;
- an open that sweeps an index file the selected MANIFEST names, or sweeps while the slots differ.

What it leaves out: when a zero step is due, pack contents, FORK frames, failed host calls (§3.8), readers,
the Bucket's HEAD, a repairing open, and an index file emptied in part (`StorePurge`). Removals are durable at once, because a leftover below `first_live` is never
read. The verdict on each open is taken where the writer starts.

## Bucket head claims

`StoreHeadClaim` runs one creator or incumbent against two claimants over one head object. A PUT
that was sent can land at any later time while the head is still the body it names, also after its
sender gave up or died. A sender sees its reply, sends the same bytes again, or sees a 412 and reads
the head once.

A body carries the history its LINK reaches, so a lost entry shows as a missing one. Bodies stand
for their own tags. What it leaves out: checkpoints and reclaim (`StoreRetention`, `StoreHorizon`),
attached Places (`StoreStreamPark`), ORIGIN and `ClaimAuth`'s expected pair, the removal tombstone,
and a provider that breaks its conditions.

## Directory purge

`StorePurge` runs `store.purge` beside a writer that puts, deletes, pins and cuts, and a reader that
takes a lease. The stopped command takes the same steps under LOCK, so its runs are the ones in
which nothing else is written. A pass whose head moved ends without an answer.

The answer is about bytes, so each file carries the values written to it. An unlinked name stays a
possible name until the directory is synced, which is why the inventory is read after that sync. A
dry run may not sync, so `CertHolds` does not cover its answer across a power cut. A purge of a
stopped Store with nothing left to remove syncs too, because an earlier purge may have died between
its unlinks and its sync (`StoppedAnswer`, `purge_recovers_at_every_barrier`).

Each cut adds one index file with the new pack's table. An ordinary cut also empties any choice of
the older files, and may move some tables out of one more; that one stays listed with tables nobody
uses. A file with no live table stays at most one cut longer. A pass's cut empties every file with
an unused table. The wrong orders, by invariant:

- `SlotsUsable`: a slot names an index file that is not synced, or a cut removes one while the
  other slot lists it, or drops a file from the list before all its live tables moved.
- `LeaseReadable`: a cut removes an index file a reader holds.
- `CertHolds`: a purge answers while an index file, listed or left on disk, holds a removed pack's
  table, or before its removal is synced.

What it leaves out: index nodes that still name a removed pack (they hold no values), page levels,
stale separators, Tiered's deferred frees, the probe allowance, an inventory that cannot be read, and
torn slots and journal tails (`StoreCommitPath`).

## Backup and restore

`StoreCapture` gives every frame its own number. A pack or segment is the set of frames in it, so
the image can be compared with the captured point frame by frame. The case that matters most is a
frame that was written but never acknowledged when a writer died: it stays in its segment, past the
end recovery gives the successor, and the copy must stop before it.

From a Directory the lease and the copy include every index file the MANIFEST lists. The run starts
with one, and each cut adds one and empties any choice of the others, so files leave the list while
the copy still needs them. `CaptureReads` catches one removed under the lease. `ImageIsPoint` catches
a copy that takes only the newest index file, or the list of a later MANIFEST.

`StoreRestore` keeps two values for each name, the one a process sees and the one on disk. A power
cut picks either, name by name. Its unmodified run first failed `OpenWhole`: a try that died between
the `EXPORT` rename and the directory sync left a fence the next try trusted without a sync. The
program had the same fault. `retry_trusts_fence` keeps it as a mutant, and
`test_la5_backup_fresh_child` covers it in the program.

With a Bucket source, `StoreCapture` has two readers. The holder's own backup keeps the listed objects
and the open tail until another holder takes the Place, and then a missing object fails it. A restore
that reads a Place takes no lease: after NotFound it reads the head again and starts over if that moved.

With a Bucket target, `StoreRestore` keeps every sent create and DELETE on the wire. It can land at any
later time and more than once, so no step may use a reply: the reservation, the packs and `head` are
each read back. Object names carry a digest over the child's identity, so a late create of one child
never lands in another's names. A Place given up gets its tombstone before the sweep, so a late `head`
create is refused.

What they leave out: direct packs, forks, sealed sources, a second capture under one lease, multipart
uploads, two processes of one attempt beside a third of another, and an object damaged after its
readback.

## Second start on one host

A later start on the same host claims the Place while the service may still serve the one before it.
Both write one stream, so a batch create that was outstanding when the later start scanned the
stream can land inside its live range. Each batch row has one epoch, and a tail is read only at the
epoch that wrote it. What it leaves out: another host's claim, a new incarnation, a settle and the
park (`StoreStreamPark`), and the bytes of entries.

## Held snapshots

`StoreSnapshot` splits a read into its resolution and the arrival of the frame, so a lease can end
between the two. On a Directory a lease ends when its last share drops. On `objects@1` and `sim@1`
time or a newer capture can also end it, and the Snapshot then answers `Reclaimed`.

What it leaves out: the steps of a cut and crashes (`StoreCommitPath`; a crash ends every Snapshot),
probes and deadlists (`StoreRetention`), followers, forks and pages.

## The final erase

`StoreErase` starts at the installed tombstone. A finish records its passed check in the head (the
gate) before the first delete, so a finish stopped later needs none of the objects it has erased.
Given the gate, deleting the receipt last is no longer what makes a retry safe.

A create that was sent twice can land after its object was deleted. When that object was the
receipt, the janitor used to refuse the Place from then on. It now accepts a head that has the gate.
`janitor_ignores_gate` keeps the old rule as a mutant, and L54r (e) covers it in the program.

What it leaves out: when a window ends (`StoreHorizon`), a restore that is still reading, and two
finishes with different designations.

## Fork journal durability

`StoreForkJournal` (STORE-SPEC §1.9, §3.5, §3.6; `store-fork.hirsel` `fork_live`) models
the window `StoreRetention` folds into one cut: a live-head fork is one writer call that
prepares the head and its id (the holder's next branch id), sends one fork frame to the
journal, waits for `durable(fork_ticket)` (the journal synced through the frame),
installs the head and advances the id, then returns success. A crash can land between
any two steps. Past the send, the caller never learns the outcome (`lost`). Frames past
the last sync survive as any prefix. Reopen loads the MANIFEST and replays the journal's
durable prefix. A cut publishes the installed heads and retires the journal it covers;
`delete_branch` is a cut. A sync is never a publication: a synced fork is in no MANIFEST
until a cut runs.

The safety claims are `AckedSurvives`, `AckedDurable` and `UniqueHeads` above: returned
success survives every reopen, a synced fork whose reply was lost may come back
(`NoLostAckRecovered` reaches it) or, if its frame never reached the disk, be gone
(`NoLostAckDropped`), an unsynced frame is never reported durable, and no reopen hands
out a branch id twice. Witnesses also reach an acknowledged fork recovered from the
journal with no MANIFEST naming it, a cut publishing a journaled fork, and a delete.

| Mutant | Seeded bug | Caught by |
|---|---|---|
| `ack_before_sync` | The call returns success once its frame is sent, before the sync (drop `durable(fork_ticket)`) | `AckedSurvives`: prepare, send, install and return with nothing synced; a crash keeps an empty journal prefix and reopen has no child |
| `reopen_next_from_manifest` | Reopen takes the next branch id from the MANIFEST alone | `UniqueHeads`: a replayed child's id is handed out again |
| `fork_during_stepped_cut` | `fork_live` runs while a stepped cut (`CutBegin` .. `CutInstall`) is in flight without calling `finish_tended_cut` first | `LineageComplete`: `CutInstall` clears `packs.live.pending_forked`, so the next cut publishes the child head without a `LineageFork` row |

`TraceStoreForkJournal` checks the crash sim's fork trace against this model. A `fork` row
is `Return` of a child with the row's name and branch id; the fork call's prepare, send, sync,
durable wait and install, and any crash, run unobserved before it. A `cut` row is a
checkpoint or a delete that publishes exactly the row's children. A `reopen` row recovers
exactly the row's children. The other rows change nothing here. Because unobserved steps add
search depth, the depth does not name the refused row. The negative control therefore uses
two runs over a `RefuseRow` constant: TLC must reach that row (`ReachedRefuseRow` violated)
and never pass it (`StoppedAtRefuseRow` holds). The control removes the child from the heads
of the first reopen after the fork, which is a returned fork lost across a crash. TLC refuses
that reopen row, because every way to reach it has synced the child's frame.
With unobserved steps between rows, TLC accepts this trace after any one row is removed.
The checker therefore also requires the row count, unbroken generations and the fork
trace's witnesses here.

## In-place edit

`StoreInPlace` checks the two rules an in-place apply rests on, for S4 throughput:

- **U1 (writer-owned pages).** A page's content changes only while every share on the path from the head holder to it is held once. The page and each ancestor take a fresh stamp before a cut captures its watermark or a Snapshot is sealed.
- **S1 (seal before apply).** The seal decision for a group is final before the first apply of the next group.

The fixture is one branch: a root over two leaves. The head holder, each held Snapshot and a cut in flight hold a root, and a root holds its leaves. Share counts are derived from those edges. Operation k writes the value k into one slot, so the journal alone gives the state at every version. An apply edits in place when the path is held once and otherwise copies from the first shared level down. The cut is paused: it captures a root share and the watermark, the writer continues, and the install writes a record only for a stamp that has none, skipping the subtree under a recorded stamp. Recovery loads the installed cut and replays the journal above its watermark.

A head directory binding names a leaf and the stamp it had when bound, and holds no share. The writer uses it only when the leaf the head's root reaches carries that stamp. The comparison must be with the head's tree: a leaf the head copied away from keeps its stamp for as long as a Snapshot holds it, so a check against the bound page's own stamp would pass. Every copy leaves its binding stale, the worst case. A bank that owns a share of each bound leaf and releases it before the apply refines this, because such a binding is never stale.

| Control | Invariant | Shortest counterexample |
|---|---|---|
| `leaf_only_unique` | `SnapshotStable` | Seal a Snapshot, then edit a slot: the leaf has one owner under the shared root and is edited in place. |
| `restamp_after_release` | `StampFunctional` | An edit changes a recorded leaf and ends its hold before the restamp. A cut taken there also breaks `CutComplete`. |
| `ancestor_keeps_stamp` | `CutComplete` | Edit a slot in place and cut: the root's stamp has a record, so the cut skips the subtree and moves the watermark past the edit. |
| `seal_after_next_apply` | `SnapshotStable` | Apply two operations, then take the first one's seal: the Snapshot for version 1 reads version 2. |
| `stale_binding_unchecked` | `SnapshotStable` | Edit a slot in place (bound), seal, edit it again (copied, the binding left stale), edit it a third time: the writer follows the binding to the Snapshot's leaf, which has one owner. |

Abstracted: a group is one operation; a journal append is durable at once; a tree has two levels and a fixed shape (no split or merge); the stamp counter survives a crash (`StoreDirectReplay` checks its recovery); records are never reclaimed (`StoreRetention` checks reclaim); recovery's replay is one step that restamps what it touches.

## The tended cut

STORE-SPEC TEND-5 runs every cut as `tend` quanta against a root pinned at the cut's start, and TEND-6 makes a write above the high-water mark wait for `tend`. Two models check it (verdict 2026-12-04 §4.4).

`StoreInPlace` splits the cut into a pin (`CutBegin`: a root share and the watermark), stepped lazy hydration (`HydrateStep` / `HydrateSwap`: materializing cold leaves left by `Recover` while commits, copies and seals continue, then attaching hydrated leaves to `cut.root` and `head`/`snaps` separately), plan quanta (`PlanStep`: one page of the pinned tree into a volatile plan, while commits and in-place edits continue), the `WorkRetire` directory-sync barrier (`RetireBarrier`: `sync_pack_directory` before MANIFEST flip) and one publish (`CutInstall`: the plan joins the record map and the watermark moves without overwriting live `head`). A crash drops the pin, hydration cursor, dir-sync state and plan. A commit waits while the journal above the installed watermark holds `HighWater` operations. `Spec` makes `tend` and recovery weakly fair.

| Invariant | Verdict §4.4 / Slice 3 | Control |
|---|---|---|
| `PlanPinned` | 1: a commit made between plan quanta is in the planned cut only if it is in the pinned base | `plan_reads_live_root`: a quantum plans the head's root, so a later commit's leaf enters the plan |
| `PlanCrashRecovers` | 3: a crash at any plan stage recovers the pre-cut state with the journal intact | `journal_retires_at_pin`: the journal retires to the pinned watermark before the publish, and a crash mid-plan loses those commits |
| `TendRelieves` | 5: backpressure never blocks the `tend` that relieves it | `backpressure_blocks_tend`: `tend` defers to the waiting commit, so nothing runs (also violates `CutPublishes`) |
| `HeadExact` | `CutInstall` and `HydrateSwap` never overwrite a live collection root modified since `Pin` | `install_clobbers_live_head`: `CutInstall` replaces live `head` with `cut.root` |
| `PublishAfterDirSync` | Slice 3: `WorkRetire`'s `sync_pack_directory` barrier precedes `WorkPublish` MANIFEST flips | `publish_before_dir_sync`: `CutInstall` flips MANIFEST before `RetireBarrier` |
| `CutPublishes` (temporal, baseline only) | 4: under fair `tend`, a due cut eventually publishes | a temporal property is not a mutant's kill; `backpressure_blocks_tend` violates it when checked by hand |

`StoreRetention` under `Rules = "tend"` splits the atomic `Cut` into the plan, which writes the cut's pack and stages the generation, the install and the pin's ack in `stg`, and `TendPublish`, the MANIFEST rename and the install. Commits, Snapshots, file removal and a crash run between them, and a crash drops `stg`. Removal takes only a file that neither the published generation nor the staged plan lists. At the publish a key written since the pin keeps its newer ref and every other key takes the cut's (the Tiered re-base, §13.10a's precedent). A write that would cross a staged residency change waits for the publish. Every other rule reads as `v2164`.

| Invariant | Verdict §4.4 | Control |
|---|---|---|
| `ListedKept` | 2: retirement follows a durable MANIFEST publish (every pack the published generation lists has its file) | `retire_before_publish`: removal reads the staged plan's list and unlinks a pack the plan retires before its MANIFEST |

The witnesses `NoTendWrite`, `NoTendRetire` and `NoTendRebase` are each reached under `tend`: a write lands while a planned cut waits, a planned cut that retires a pack is staged under such a write, and the re-base meets a key both the cut and a later write changed. The re-base is exercised and not checked: no invariant reads the head's refs, so a re-base that dropped the newer ref would pass. `ListedKept` holds in every other `StoreRetention` baseline too. Abstracted: the plan stages of AP16 are one action in `StoreRetention` and one page per quantum in `StoreInPlace`; a cut-made operation's caller waiting for its publish; the eligibility states TEND-5 discharges other than Tiered residency and Snapshot leases (STORE-SPEC "The tended cut" gives each one's argument).

## Format 15 direct packs

`StoreDirectPack.Closure` reads each unit's own set of pack identities. A GROUP can introduce a pack before a base lists it. A base records its allocation frontier. `Live` includes the selected base and its uncovered GROUP.

| Projection | Bounds and observations |
|---|---|
| `StoreDirectPack.DirectSpec` | Four pack ordinals, up to three bases, one row, one reader lease, one durable holder and one outstanding introduction. Reserve, seal, commit, erase, stepped cut (`CutBegin` .. `CutInstall`), abandon, crash/reopen and source removal are distinct transitions. `Reserve` requires no stepped cut in flight (`settle_writer_cut`); omitting that guard (`direct_reserve_during_cut`) violates `DirectPackOrder`. A Pin or DeferredFree row contributes the same physical obligation here. The Tiered model checks their individual cut mechanics. Reopen loses the volatile hold and in-flight cut, resets allocation to the durable frontier and sweeps after recovering the prefix. Follow selects a captured GROUP whose source files may since have been reclaimed. |
| `StoreDirectReplay.Spec` | Up to four live ops. An ordinary edit draws one stamp live and one or two on replay. A direct edit carries its fixed stamp. TLC checks unique live frame stamps and the allocator's lower bound for full and incrementally extended prefixes. A witness requires a real collision with an earlier private draw and a follower re-base. |

The direct controls exercise commit before seal, sweep before replay, stale abort, follower advance without fetching the pack, and both replay stamp collisions. Each row of `mutants.txt` names the invariant that must report the error. The default `proofs_check store` runs these baselines, controls and witnesses with real TLC.

A model pack is an immutable identity. `Seal` stands for the completed file+directory barriers or exact object creation. A model GROUP stands for an accepted prefix after native framing and D6 have selected its end. `EraseValue` projects a later logical deletion in that suffix without changing its pack dependencies. File contents, checksums, provider fences, host-stream cutoff selection, allocator exhaustion, I/O budgets, latency and fair cleanup scheduling require product laws. These are bounded safety results.
