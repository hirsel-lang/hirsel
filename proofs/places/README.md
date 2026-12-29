# Places safety checks

The installed App owns one approval for its Place namespace. The approval
names member groups and configurations of created Places. Each name has its
own rights. Starting a Place gives it no rights. The controller checks the
current approval before looking up a receipt or a key. An authorized member
can retry an operation another member started.

| Check | Covers |
|---|---|
| `Places/*.lean` | All histories of the control record, current rights, birth identity, quota and guest bindings. |
| `Places.tla` | Concurrent ensures and forks at quota, replacement, removal, controller loss, a partitioned host and a restored Store in bounded worlds. |
| `PlacesGrants.tla` | Withdrawal while launchers have calls and renewals in flight, with partitions, expiry and takeover. |
| `replay/` | A control record over the real `store@1` with simulated power cuts. Lean and TLC also check its recorded runs. |

The Fleet law [`a_new_approval_changes_holders_and_limits_only`](../../core/programs/fleet/affinity_unit_laws.hirsel)
uses the production controller. A created Place tries its starter's receipt
before and after its configuration is named. The member removed from the
approval tries both the receipt and the key. The law also checks the birth,
charges, generation and new limit.

## The host interface

The names follow the `places` operations of
[the direct shells](../../runtime/hirsel-direct-shells/README.md).

| Interface | Lean | TLA+ | Trace |
|---|---|---|---|
| `generation` | `Store.gen`, `Binding.gen` | `store.gen` | `generation` |
| `birth`, 41 bytes | an index into `Store.entries` | a slot | the text, never used twice |
| holder | `Request.holder`, `Binding.holder` | a name in `Holders` | a group or configuration name |
| `fence` | `Binding.fence`, `Control.fence` | `Fence`, `seen` | `fence` |
| 1 ensure, 8 fork | `Store.ensure` | `Stage`, `Commit`, `Reply` | `take`, `commit`, `answer` |
| 7 resolve_cut | `Event.settle` | `settle` | `commit` |
| 2 remove | `Event.retire`, `Event.erase` | `Stop`, `retire`, `Finish`, `Wipe`, `erase` | `stop`, `commit`, `answer`, `wipe`, `erase` |
| 22 confirm | `Cell.confirm` | `Confirm` in `TracePlacesGrants` | `confirm` |
| 23 call | `Cell.run` | `Call`, `Answer` | `start`, `finish` |
| replace approval | `Store.replace` | `Replace` | `replace` |
| 25 withdraw | `Control.step` | `Replace`, `Order`, `Acknowledge`, `Conclude` | `replace`, `order`, `acknowledge`, `conclude` |

A replacement changes the holders and limits in one transaction. It keeps
the generation, births, keys, receipts and charges. A lower limit may leave
usage above the limit. Each new birth must fit both current limits.
The registry models ordinary replacement. The launcher model couples a
replacement to a withdrawal that fences outstanding leases.

The fence is one number for the namespace. Every withdrawal and every new
controller tenure raises it, and it never falls within a generation. The
interface fixes only that a confirmation with an older fence is malformed.
A restored Store starts a new generation, and fences are compared only
within one.

Operations 3, 5, 6, 14, 15, 16, 19 and 20 move no quota, identity or
authority and are not modelled.

## Lean

`lake build` in this directory checks every proof on the core library
alone. `Places/AxiomAudit.lean` fails the build if a theorem here depends on anything but
`propext`, `Classical.choice` and `Quot.sound`, so on `sorry` too.

- **Identity.** `one_birth_per_key`, `retired_for_ever`,
  `late_retry_is_gone`, `reuse_is_a_fresh_birth`,
  `restored_store_refuses_old_requests`.
- **Approval.** `installation_owns_namespace`, `other_app_refused`,
  `current_approval`, `only_named_rights`, `denied_before_lookup`,
  `dropped_holder_is_denied`, `replacement_replays_for_new_holder`,
  `replacement_keeps_charges`. The typed reference proofs also include
  `authority_is_never_made` and `bytes_confer_nothing`.
- **Relay header policy.** `Places/RelayPolicy.lean` proves request-vs-response
  header-redaction predicate separation (`relayRequest_strips_sensitive`,
  `relayRequest_preserves_safe`, `relayResponse_strips_origin_state`,
  `relay_compose_boundary`, `asciiLower_idem`, `stripSensitive_idem`) and
  negative controls (`request_predicate_leaks_set_cookie`,
  `response_predicate_leaks_cookie`, `case_sensitive_strip_leaks_mixed_case`,
  `unvalidated_post_strip_addition_leaks`).
- **Typed references.** `bound_reference_is_exact`,
  `reference_reaches_only_its_birth`, `retired_reference_never_rebinds`.
- **Bindings.** `binding_never_moves`, `another_birth_closes`,
  `authority_expires`, `fence_never_falls`, `withdrawn_binding_is_refused`,
  `retained_binding_is_confirmed_again`, `stale_fence_is_refused`,
  `credits_bound_every_reference`.
- **Quota.** `quota_is_conserved`, `ensure_debits_its_birth`,
  `racing_ensures_make_one_birth`, `retirement_refunds_once`,
  `only_retirement_refunds`, `charges_fit_current_limits`.

`mounted_copy_would_resurrect` shows why a restore needs a new generation.
`Places/Replay.lean` runs the recorded traces through the same definitions
during the build.

### Release recipe admission

[`Recipe.lean`](Places/Recipe.lean) checks [admission steps 6 and 7](../../docs/spec/launch.md#release-recipe-and-host-assembly)
on decoded inputs. Each export starts a separate walk. `walk_exact` proves
that the finite search finds exactly the nodes reachable by paths, including
on cyclic input. `accepted_exact` equates listed objects with those reached
at a grant, group, member or slot. The six object kinds have distinct
constructors. A member selects its body's own annex. Archives include length.
`sharing_preserves_all` gives one admission entry for a shared object and
characterises every export and site in that entry. `accepted_slots` checks
the member's entire binding vector against its body's slots.

The model assumes the following facts at its boundary.

- Steps 1–5 supplied canonical directories, checked hashes and lengths, decoded
  bodies and paired annexes. Packs and installed groups are expanded. We
  model the native archive table. Decoding, prepared evidence, Wasm callbacks,
  the verification cache, resource limits and the later backend and CoreIR
  checks are outside these theorems.
- Natural numbers stand for opaque digests. Member and foreign addresses
  stand for the distinct results of hashing their canonical inputs, including
  the archive table, identity, header and prefixed symbol for a foreign call.
  We assume these addresses do not collide. The input supplies trusted
  builtin identities and signatures, header signatures and interface names,
  and the partial typed value hash (undefined for an ill-typed value).
- Identity and closed signature equality are exact. The body facts supply
  visibility, waiting, the capability parameters in declaration order,
  the exact zero-argument runner ReplayEntry signature and PACK-15 adapter
  availability. The model checks grant ordinals, word widths, kinds, interface
  identities and selected archives. Outside resource approvals, native
  format and symbol checks and adapter generation are separate checks.
- `distinct_assemblies` takes injectivity of the assembly hash on the
  canonical seven-field payload as a hypothesis. The recipe and toolchain
  digests and the ordered link inputs are supplied. No hash property is
  introduced as an axiom.

[`RecipeFixtures.lean`](Places/RecipeFixtures.lean) and
[`recipe_closure_fixtures`](../../compiler/hirsel-code-admission/tests/recipe_fixtures.hirsel)
read the same rows. Each row specifies a Serve export, an optional call,
its binding, an optional listed callee and the verdict required by the
specification. The native law builds fresh loose objects and sends them
through streaming publication admission. Lean uses symbolic addresses for
the same groups. Both check every row against the last column. This tests
agreement on those examples only. **Missing coverage** is the positive
handler case with a freshly emitted, cleared recipe at version 21 or later.
These synthetic inputs do not exercise a handler.

## Models

Run a cell with [the formal checks](../gate/check/README.md):

```sh
proofs_check places --module Places
proofs_check places --module PlacesGrants
```

| World | Bounds | Generated | Distinct | Depth |
|---|---|---|---|---|
| `Places` | three ensures racing for one slot, one takeover | 1,733,934 | 316,478 | 30 |
| `PlacesFork` | a fork reserving the last slot | 959,756 | 190,737 | 30 |
| `PlacesRestore` | two ensures issued after a restore, a takeover, a partition | 868,495 | 167,256 | 31 |
| `PlacesProgress` | liveness, a takeover and a healing partition | 67,771 | 15,168 | 23 |
| `PlacesGrants` | two launchers, one replacement, one partition | 215,281 | 23,168 | 20 |
| `PlacesGrantsTakeover` | one launcher, longer validity, a takeover | 25,680 | 4,698 | 15 |
| `PlacesGrantsProgress` | liveness, a takeover and a partition | 8,741 | 1,656 | 14 |
| `PlacesRecipe` | two concurrent admissions sharing one object | 7,276 | 2,228 | 29 |
| `PlacesRecipeProgress` | the same world with fair workers, recovery and input | 7,276 | 2,228 | 29 |

`PlacesApproval.tla` supplies both models with two approvals for one installation.
The replacement drops `group/web`, keeps `group/jobs` and lets
`configuration/rooms` call. Only the two groups can call initially.
A renewal must use the current names. An older lease may still serve until
the launcher reaches the withdrawal fence and drains, or the lease expires.
A successor assumes every launcher has a full lease left.

Every world closes with no violation. `Removed` and `Answered` hold in
`PlacesProgress`, and `Withdrawn` in
`PlacesGrantsProgress`. `PlacesUnhealed` never heals
the partition and `PlacesGrantsTimeless` never lets time pass, so each must
violate its law. The `Witness` configurations show that the runs the design must allow
are reachable.

### Recipe admission and collection

[`PlacesRecipe`](PlacesRecipe.tla) covers [admission](../../docs/spec/launch.md#release-recipe-and-host-assembly)
through the synced pending record. Two clients each request a recipe containing
one shared object and one private object. The three objects have listed lengths
1, 2 and 3. Initially only the shared object is durable. An attempt can reserve
3 bytes of staging and the host has 5 bytes in total.

The host reserves existing objects under the collection lock before computing
the missing set. It charges the whole set before answering once. Each byte
arrives in private staging. After admission, each sync makes one object durable
and pins it against collection. Publishing transfers the pins to the pending
record. A refusal or disconnect clears the attempt. A crash can strand a synced
prefix or lose a reply. Restart reconciles attempts before collection resumes.
There is at most one crash and one retry across both clients. Published roots
never expire.

`Complete`, `Reserved` and `Covered` check that every object a published recipe
needs is durable, pins still refer to durable objects and the reservation and
missing set together cover the recipe. `Bounded`, `OneRound` and `Released` check staging
charges, the fixed reply and cleanup. The witnesses exercise shared pins,
host-wide staging contention, two successful publications and a retry after
the host crashes before acknowledging publication.

`Finished` requires both attempts eventually to stay closed with their
resources released. A refusal counts as completion. Restart and each host
worker are weakly fair. Each continuously incomplete stream must eventually
deliver a byte or time out. `PlacesRecipeUnfair` drops only this last assumption
and can stall with both a pin and a staging charge. Neither retry nor collection
needs fairness.

Keys stand for typed objects. The model abstracts decoding, binding and other
admission checks to success or refusal. It omits individual filesystem writes,
assembly internals, image collection, remote storage, activation retention and
handler execution.

### Counterexamples

Each `Fault` breaks one rule, and TLC must then violate the named law. The
configuration is the name below followed by `Negative.cfg`.

| Fault | The broken rule | Violation |
|---|---|---|
| `PlacesCheck` | Quota is decided when a request is staged, not when it commits. | `Bounded` |
| `PlacesFork` | A fork charges when it settles, not when it is reserved. | `Conserved` |
| `PlacesCharges` | Removing a holder clears the charge for a standing birth. | `Conserved` |
| `PlacesReceipt` | A dropped holder can read a previously recorded answer. | `CurrentRights` |
| `PlacesRefund` | Retiring a retired birth refunds again. | `Conserved` |
| `PlacesFence` | A deposed controller still commits. | `OneBirthPerOperation` |
| `PlacesForget` | Retirement deletes the operation's answer. | `OneBirthPerOperation` |
| `PlacesGeneration` | A request from an earlier generation is accepted. | `NoStaleIntent` |
| `PlacesCopy` | A copied Store is mounted without a new generation. | `NoResurrection` |
| `PlacesEarly` | An answer leaves before its transaction is durable. | `Acknowledged` |
| `PlacesLocal` | The host confirms a removal the controller has not retired. | `ConfirmedRetired` |
| `PlacesServing` | A birth retires while its host still serves it. | `RetiredIsQuiet` |
| `PlacesEager` | A host erases bytes before the retirement is confirmed. | `ErasedIsRetired` |
| `PlacesEvidence` | Erasure is recorded while the bytes remain. | `ErasedIsProved` |
| `PlacesGrantsDropped` | A launcher acknowledges the order while still serving the dropped holder. | `WithdrawnIsQuiet` |
| `PlacesGrantsDrain` | A launcher acknowledges with a call still running. | `WithdrawnIsQuiet` |
| `PlacesGrantsPartition` | An unreachable launcher counts as cleared. | `WithdrawnIsQuiet` |
| `PlacesGrantsDeadline` | A call outlives its lease. | `WithdrawnIsQuiet` |
| `PlacesGrantsTakeover` | A new controller assumes no renewal is outstanding. | `WithdrawnIsQuiet` |
| `PlacesGrantsDeposed` | A deposed controller still renews. | `WithdrawnIsQuiet` |
| `PlacesGrantsForget` | A launcher takes a renewal older than its fence. | `WithdrawnIsQuiet` |
| `PlacesGrantsReplaced` | A renewal uses the previous approval. | `CurrentRights` |
| `PlacesGrantsStarter` | A created Place gets its starter's call right. | `OwnRights` |
| `PlacesGrantsOthers` | A renewal omits callers the new approval allows. | `OthersKeep` |
| `PlacesRecipeLackFirst` | The host computes the missing set before reserving existing objects. | `Covered` |
| `PlacesRecipeIgnorePins` | Collection ignores live reservations. | `Reserved` |
| `PlacesRecipeEarlyPublish` | The pending record is visible before the last object sync. | `Complete` |

## Replay

The control record in `replay/control.hirsel` runs each act as one Store
transaction. The replay checks three kinds of history.

- **Crashes.** Twenty-one acts, each with an answer, births and charges worked out by
  hand. Power is cut before every write of each act, and once more between its
  commit and its answer, keeping or dropping every change no barrier covered.
  Recovery shows the act whole or not at all, and its repeat takes effect once.
- **Worlds.** Seeds deliver requests late, twice, reordered or never, lose
  replies, cut the power inside grouped commits, partition or lose the host, and
  replace the Store with a stale copy, synced before it is opened. Every row recounts the laws from
  the entries and the history.
- **Launchers.** Seeds run two launchers through renewals, calls, replacement,
  withdrawal, partitions and takeover. A concluded withdrawal must be quiet.
  A subsequent renewal must serve both the retained and newly named callers.

```sh
HIRSEL_MAX_JOBS=2 hirsel test proofs/places/replay --all -j 2 --test-timeout 300 --grant Tasks --grant Fs
```

Run it from the repository root. The trace laws compare the run with `traces/`
and print the run from the first line that differs. The runner keeps 64 KB of
that, so a longer run takes more than one round to record.

## Traces

A trace is one JSON object to a line. A producer that writes these rows can be
checked against the models without the harness:

```sh
cd proofs/places
TRACE_FILE=/abs/run.ndjson java -cp "$TOOLS/tla2tools-1.8.0.jar:$TOOLS/CommunityModules-deps.jar" \
    tlc2.TLC -workers 2 -deadlock -noGenerateSpecTE -config TracePlaces.cfg TracePlaces.tla
```

TLC must report `TraceUnfinished` violated: it accepted the last row. A run that ends
without error was refused at the row after its depth.

The first row is the scenario. For `TracePlaces`:

| Field | Value |
|---|---|
| `fence` | the controller's fence before the first event |
| `requests` | each operation's `operation`, `holder`, `key`, `seed`, `room`, `fork`, and `later` if it is issued only after a restore |
| `initial`, `replacement` | owner, named holders with rights, namespace limit and tenant limit |

`TracePlacesGrants` takes the same pair of approvals together with `hosts`,
`validity`, `generation`, `birth` and the ordered `names` for indexing held
bindings. The model uses bit 0 for ensure and bit 2 for the launcher's
abstract call permission. These masks are local to the proofs.

Each subsequent row is `{"index", "event", "state"}`, counted from 0.
The state includes the full current approval. Registry rows report usage and
settled receipts. Launcher rows include the fence, withdrawal mark,
conclusion and each launcher's lease, pending renewal, holders and busy calls.
A binding carries generation, birth, holder and fence.

In `registry-late` the dropped holder gets a real birth from an old receipt at
index 23. In `grants-late` the launcher admits the dropped caller at index 17
after conclusion. Lean and TLC must refuse each altered run at that row.

### Recipe traces

[`TracePlacesRecipe`](TracePlacesRecipe.tla) checks ordered host events
against the same actions as the model. The first row declares the event count,
object sizes, initial durable keys and each client's closure. Event indices
start at zero. `Reserve` reports the held keys, `Lack` and `Answer` report the
requested keys, `Receive` names a key and one byte, and `Sync` and `Collect`
identify the affected key. Each row's `state` gives the durable keys, union of
live pins, published clients and staging bytes charged after the event.

The [synthetic example](traces/recipe-model.ndjson) reaches `TraceUnfinished`
after all 21 events. The [altered collection](traces/recipe-model-collect.ndjson)
tries to remove the second client's reserved object at index 11 while another
object is collectible. The [altered publication](traces/recipe-model-publish.ndjson)
publishes before the last sync at index 16. TLC must stop at depths 12 and 17
respectively, counting the initial state.

The refusal (`recipe-upload-refused`), disconnect (`recipe-upload-aborted`) and
restart (`recipe-upload-restart`) traces are captured live from the assembly
worker's admission dispatcher during `proofs_check places --module TracePlacesRecipe`.
Two recipes share a body and have different annexes. The refusal run opens both
attempts. The restart run kills the worker after the first payload byte reaches
staging. Each retry must return `Admitted` before the capture writes its trace.
The worker then installs each closure object, a `Sync` row, and keeps the
attempt's pins. The disconnect run goes on: the host releases the admitted
attempt, the second attempt reserves the shared body inside the collection
fence, and a sweep removes only the abandoned annex. `Refuse` is sampled after
the host's `Release`, which is what ends the refused attempt's pins. The recipe
object itself is outside the model, and no trace reaches `Publish`, because the
Catalog writes the pending row.

For each live capture, `proofs_check places --module TracePlacesRecipe` also
replays a paired negative control (`recipe-upload-refused-leak`,
`recipe-upload-aborted-collect`, `recipe-upload-restart-retained`) that mutates
one post-event row's state (leaking a refused attempt's staging charge,
collecting a pinned shared key, or retaining pre-crash pins and charge across a
restart) and checks that TLC stops at that row's depth (`index + 1`).

The [recorder](recipe_upload_record.hirsel) projects the three typed objects to
`shared`, `left` and `right` in that order. Their hashes, kinds and real lengths
are in the header. Each staged chunk becomes one model byte. The recorder checks
that cumulative bytes reach the listed length exactly on the last model byte. It
preserves event order, real chunk sizes, offsets and staging charges. Replay
checks reservation and cleanup ordering. The worker tests check byte limits.

## Limits

- The model covers root approval rights for valid holder names. Fleet resolves
  caller identity and validates approvals. Separate explicit grants, reserved
  scopes and interaction with other namespaces of the tenant are outside this
  model. The Fleet law checks concrete examples. There is no refinement proof
  from the controller or launchers to these definitions.
- The registry models a key conflict and exhaustion as recorded outcomes.
  Fleet records successful ensures and can retry a refusal when conditions change.
- The control record is on a simulated disk through the real Store. The
  launchers, their leases and the messages are values in memory. Writes torn
  by a power cut are covered by the Store's own laws, not here.
- TLC covers the bounded worlds above. Liveness assumes that the
  controller keeps working. Removal also needs the partition to heal, while a
  withdrawal ends without its launcher once the lease runs out.
- One validity bound stands for time everywhere. It must already cover clock drift.
- Lean's `Nat` stands for the 64-bit numbers. Exhausting them is not modelled.
