# Command reference

See the [command-line interface](cli.md) for installation, builds and the dev loop.

## Workloads

`hirsel ps [--context NAME|/FILE] [--after NAME] [--json]` lists groups in the selected
authority. A page includes the current activation, health and observation age. The host
computes that age from its monotonic clock when it writes the answer. The `observed_at`
field records the observation's wall-clock timestamp. `ps` and `status` read the host catalog
and sample the resident memory of each selected live, dedicated serving process. The optional
`rss` record contains bytes and its own Unix millisecond `sampled_at`. A packed Place shares
a process and has no attributable RSS. The optional `mailbox_depth` record contains the
latest reported count of messages queued for the selected Place's Head and the Unix millisecond
`sampled_at` of that reading. A zero depth records an empty mailbox. While the host retains an observed serving exit,
`last_exit` identifies its generation and leader status. On managed Linux hosts,
`last_exit.oom_kills` counts processes killed by the kernel OOM killer in that workload's
cgroup from launch through leader exit.
Zero is a measured count. When the process of a pool ends, each Place that ran in it gets that
process's count. A missing counter, or the end of one Place while its pool runs on, yields null.
Any other fact the host cannot know is null with `--json` and `unknown` in text.
`health` is `Serving`, `Starting`, `Cold`, `Failed` or `Unknown`. An observation older
than 5 s no longer shows what the group does now, so its health is `Unknown`.
A parked group stays `Cold` and takes no lease.
Each `ps` row and the `status` snapshot also list `owed`: the background work the group's serving Store owes
([STORE-SPEC §1.16](../../core/programs/store/STORE-SPEC.md)), one entry per duty with its
cause and `for_ms`, the time since the host first saw that duty owed on its monotonic clock,
aged at answer time as the observation age is. Each entry is
`{"duty", "cause", "for_ms"}`, with `projector` naming a `projector` duty's projector and
`store_id` a `stream_settle` duty's Store. `--json` carries the list, empty when nothing is
owed and null when the group is not serving and so reports none; plain `status` prints a row per entry and plain `ps` counts them per group. A group with owed work keeps its `health`, and `--ready` reads only
`health`: such a group is serving and ready. Automation alerts on a non-empty list and its
`for_ms`.

`hirsel host show [--context NAME|/FILE] [--json]` reads the selected host's Fleet node
ledger (RUNNER-SPEC §14.12): its enrolled node ID, pinned Fleet key and bucket
coordinates, its incarnation,
`running_places`, the most Places it runs at once, how many Places are
live and how many are reserved for incoming moves, each reservation, and each group's last assignment. An assignment is
`current` when this
incarnation took it. On a Fleet-streamed host it also lists `stream_owed`, the
host stream's owed work as its journal helper last reported it (fleet.md "Owed work"),
in the same entries, or null while the journal helper has not reported.
The catalog pins the public seed and controller-allocated node
at enrollment. The host accepts assignments and reservations only under the pinned
Fleet assignment key.

`hirsel fleet control --state DIR --listen IP:PORT [--founder]` runs the Fleet controller
([FLT-4](fleet.md#flt-4-scoped-takeover-barrier-membership-routing-and-drain)). With `--founder`,
it initializes the founder controller identity on first start and serves founder enrollment.
`hirsel fleet status --state DIR [--json]` prints the controller and one record per roster
node: incarnation, `serving`, `draining` or `drained`, Places held, incoming permits,
owed releases and, per reason, the Places that stayed awake past their idle deadline
(`awake`, RUNNER-SPEC §14.4), as the node last reported them. It then lists the web names of
the Apps, each with its host, its certificate and what its DNS does or needs from the operator
(`web_names`, at most 64, and `web_name_count`). It also names each App that no other host can
take over now, and why (`stranded_apps`, at most 64, and `stranded_app_count`). For retired
Places that keep their Store it shows the App, Place, last host and erase command
(`kept_stores`, at most 64, and `kept_store_count`). Replace `DIR` in the command with the
controller's state directory.

`hirsel fleet drain NODE --state DIR [--wait[=DURATION]] [--json]` closes
admission to NODE and prints `drain accepted` with the receipt. `--wait` returns once the
record is completed, exits 75 if the receipt went stale, the controller stopped
answering or DURATION passed, and exits 1 if the drain was ended first.
`hirsel fleet drain NODE --end --state DIR [--json]` ends the drain: NODE admits Places
again. Moves already permitted finish, and Places that have not
moved stay on NODE. On a node that is not draining it exits 0 and changes nothing. `--end`
refuses `--wait`.

`hirsel fleet remove --place P --state DIR [--wait[=DURATION]] [--json]` requests
[Place removal](fleet.md#removing-a-place). With `--json`, the command prints one
envelope with the last removal record it received under `result`. With `--wait`,
it writes the envelope when the wait ends. A wait that times out exits 75.

`hirsel fleet review --group NAME --registration HEX --place P --node N [--request-id HEX] [--context NAME|/FILE] [--json]`
records the reviewed seat for root group NAME with the controlling catalog of the selected
context. HEX is the deploy operation ID that the catalog holds at the `registration` stage,
either bare or as `host/<catalog>/<id>`. The command reads that hold and builds a
one-child, one-seat review. The review admits the held registration and seats it at Place P
on node N with the command the catalog stamps. Its parent is a fresh request ID unless
`--request-id` names one. The command saves the seat beside the operation receipt, sends
the pinned `ReviewPlacementAsk` and checks that the answer is the SHA-256 of the review.
Rerunning it with the same `--request-id` and arguments resends the same review. `next`
names `hirsel op decide` for the registration and then `hirsel fleet place`.

`hirsel fleet place --request-id HEX [--context NAME|/FILE] [--json]` sends the
[operator Placement](fleet.md#flt-4-scoped-takeover-barrier-membership-routing-and-drain)
that `fleet review` saved under HEX, carrying its review digest, to the controlling catalog.
`PlacementAccepted` exits 0 with the node and incarnation under `result`, and `next`
names `hirsel status --group NAME --ready`. `creates_places` says whether the release
creates Places, or is null when the host could not say. Unless it is false, `next` also names
`hirsel fleet places-approve`. A refusal exits nonzero with the controller's
reason, and it is the committed verdict for that seat. A `busy` answer, a lost connection
or an unrecognised reply carries no verdict and leaves the effect `possible`: `next` is
the same command, and resending it is safe.

`hirsel fleet places-approve --group NAME --tenant-limit N --operation-limit N [--approve DIGEST] [--context NAME|/FILE] [--json]`
prints the [terms](fleet.md#place-identity-and-the-registry) on which the group's App may create
Places: the App, each holder with its rights, the rooms and the limits. `next` is the same command with `--approve` and their digest. That command
approves the terms and answers `PlacesApproved` with the namespace number under `result`. If
the terms have changed since, it exits 1 and approves nothing. `places-limit`,
`places-list`, `place-inspect`, `place-history` and `place-retire` take that number as `--namespace`.

`hirsel fleet place-history --namespace N --birth BIRTH --days N [--request-id HEX] [--context NAME|/FILE] [--json]`
sets for how many days the [old versions of one Place](fleet.md#place-history-retention) are
kept; `0` keeps none. `HistorySet` exits 0 with the revision under `result`, where `from` says
that it holds from the Place's next checkpoint. The command makes a request ID and returns it
as `request_id`. A lost answer exits 75 and `next` repeats that request, which is safe.

Execution approval uses the operator's private controller directory and its
`fleet.sock`. Keep the enrollment and admission record outside the restore set.
The commands accept inline strict typed JSON. Encode every u64 as a decimal
string, each StoreId or domain as `["hi","lo"]`, and byte strings as standard
padded base64. Except for the nonempty namespace, each byte string is 32 bytes.

1. `hirsel fleet execution-fence --state DIR --node N --group NAME [--json]`
   arms or polls the slot. Each poll invalidates the previous token. Under
   `result`, `token` is single-use and `candidate` and `request` are nullable
   observations. Wait for a candidate with no request. Compare every field
   against independent deployment, original registration and live custody evidence.
2. `hirsel fleet authorize-execution --state DIR --token BASE64 --deployment JSON [--json]`
   takes `{control,bucket,node,incarnation,candidate,policy,predecessor}` before
   opening. Pin the external control StoreId, exact bucket
   `{endpoint,aws_region,name,prefix}`, node and authenticated link incarnation.
   Supply the approved candidate
   `{group,incarnation,place,registration,custody,original,activation,binding,release,executable}`
   and policy `{namespace,original,creation,all_inside,authority}`. Use the original
   Place StoreId, consumer-selected namespace and confinement digest, and the
   independently enrolled Ed25519 assignment public key. Creation is SHA-256 of
   `hirsel.execution.creation.v1`, one zero byte, registration and custody in
   order. Supply `{"Creation":creation}` only with affirmative proof of genesis and
   no admissions, otherwise `{"AdmittedThrough":commitment}` from the last
   independently retained admission. Success returns `result.authorized=true`.
3. Fence again until the request arrives. Independently verify the submitted
   `{policy,opening,challenge}` including the fresh challenge and the exact opening
   `{term,store_id,branch,version,activation,binding,release,executable,nonce}`.
   The term is `{domain,group,incarnation,generation,prior_retired}`. Require
   `prior_retired=true` and numeric branch zero. Verify live custody and current
   descent from the original Place, then hash the complete binary object at
   `PREFIX/place/P/head`. A digest alone cannot establish lineage.
4. Persist the intended witness independently before running
   `hirsel fleet witness-execution --state DIR --node N --token BASE64 --request JSON --place-head HEX --vacant JSON [--json]`.
   Supply the SHA-256 as 64 hex digits and explicit `null` for adjacency or
   `["FIRST","LAST"]` with independent proof of no admissions throughout the
   inclusive gap. Retain the returned `result.commitment` as the next predecessor.
   Admission records a durable decision. Delivery and consumer acceptance are
   separate. A refusal or uncertain reply exits nonzero. Reconcile independently
   before another attempt. Neither the response nor a co-restored file proves
   continuity.

`hirsel fleet restore-source --place P --state DIR [--json]` prints Place P as a restore
source ([FLT-6](fleet.md#flt-6-code-trust-revocation-clearance-transport-and-bucket-boundaries)):
the Place's prefix `PREFIX/place/P/`, the code prefix `PREFIX/code/`, and the IAM policy to
grant the restore principal, which reads those two prefixes and nothing else. For a Place
whose removal is `Retained`, it adds the tombstone pair and the receipt's name, digest and
length, taken from the removal row. With `--json`, `result.source` is the Place
configuration a restore reads, without the checkpoint key. A Place with no row, a removal
not yet pinned, an erased Place and a Place retired with no receipt exit 1.

`hirsel fleet invite --state DIR [--failure-domain LABEL] [--expires-at UNIX_MS] [--json]`
prints a single-use `hj2_` bearer or a JSON envelope with `result.token`. Expiry
defaults to 15 minutes from minting. An optional failure domain must match
`[a-z0-9][a-z0-9._-]{0,62}`. The domain is fixed for that enrollment. Omission
appears as `null` in the member's status row. The JSON mint reply also supplies the public
`invitation_id` for `hirsel fleet revoke INVITATION_ID --state DIR` before redemption. The controller allocates the node when a
host redeems the token. Placement plans use the controlling catalog's
`PlacementAsk` with a 16-byte request ID, a group, a Place number, an optional set of
eligible nodes, the assignment or move action and an optional reviewed seat. The
controlling catalog refuses a new assignment that names no reviewed seat (see the
Fleet specification's operator placement). The returned verdict identifies
the original request and the chosen node and incarnation, or the cause of refusal.

`hirsel status --group NAME[@INCARNATION] [--ready] [--json]` reads one host snapshot.
Plain status exits 0 for a readable group. Readiness exits 0 for serving evidence whose
monotonic age is at most 5 s, 1 for a known unready state (`Starting`, `Cold` or `Failed`)
and 75 when evidence is missing or indeterminate (`Unknown`). Both refusals carry the row
they judged and the code `unready`. The result's `unobserved` list names `archive`, which
is outside the host's observation coverage. `revision` is the deployment revision that the group
runs, or null when no deployment recorded it. When a later revision is saved and the group does not
run it, `update` holds that `revision` and the reason in `refused`, or null in `refused` while the
update is open. Otherwise `update` is null. A group whose
first release was refused does not exist. When a deployment revision has the group's name, the
`unknown_group` refusal names the operation that holds the reason.

`hirsel logs --group NAME[@INCARNATION] [--follow] [--after CURSOR] [--json]` emits
bounded NDJSON pages of lifecycle metadata with a cursor scoped to the host and
incarnation. Use the cursor to resume. A `gap` record requires a fresh snapshot.
The final `end` record carries the finite envelope in `payload`. Diagnostic
text, guest bytes and tape frames are excluded.

`hirsel tail --group NAME[@INCARNATION] [--context NAME|/FILE] [--follow] [--after CURSOR] [--json]`
reads bounded, non-consuming pages of live telemetry ring records (at most 64 KiB of
records per poll, with an opaque hexadecimal cursor of at most 4 KiB) from a serving
workload through the pinned operator socket. It reads only what is in the live ring,
stores nothing, and does not wake a parked group. Without `--json`, it prints each
trace's span tree with child spans and events indented beneath their parent; with
`--json`, it emits v2 NDJSON `StreamRecord` lines (`event`, `gap`, `refusal`, `end`).
When records were overwritten before the cursor caught up, `tail` reports a gap and
continues from the host's resynced cursor. A serving group whose host does not have
telemetry enabled is refused with `invalid_input`.

`hirsel rollback --revision REV [--plan] [--plan-out FILE] [--context NAME|/FILE] [--request-id D] [--json]`
plans the return of an App to the earlier deployment revision `REV`, without `app.hirsel` on disk. `REV` is the
64-character hexadecimal digest of a retained revision before the current head (7 by default). The host keeps the
code of those revisions, and refuses the current head, an older revision and an unknown one before it
writes anything ([launch.md](launch.md#release-recipe-and-host-assembly)). `--plan` gives the same
refusals.

A rollback saves a new revision after the current head and runs it through the ordinary deploy. Each
member that `REV` deployed gets the release, memory, grants, arguments and listeners it had in `REV`,
in the order `REV` declared. A member already at that release keeps
running and isn't restarted. A retained release that can't read what the current release stored is
refused as any deploy is: `migration refused: ` and the refusal's line, with its code, collection,
field path, stored schema number, row count and remedy
([STORE-SPEC §1.2](../../core/programs/store/STORE-SPEC.md) "The evolution plan"). Its headline,
`SE101 accounts Account.bonus`, is the one the deploying release's rehearsal printed in its
`rollback:` line.

For an App deployed from source, a member that a later revision added isn't part of `REV`. As with any
source deploy that leaves a member out, it keeps running and keeps its Store. The review names it in
`result.rollback.changes.members.left_running`. A member that a later revision left out still runs, and
gets its release of `REV` back. A rollback that needs a group which has since been retired is refused.
[Installed Apps](app.md#installing-an-app-archive) retire and restore members instead.

The command only plans: it exits 0 with `Planned`, or `AlreadyAt` if nothing would change, and the App
stays as it is. Save the plan with `--plan-out rollback.json`, review it, and submit exactly that plan
with `hirsel op decide @rollback.json [--wait]`.

## Debug commands

| Command | Result |
|---|---|
| `hirsel debug bundle [package-dir] --out FILE [--entry DEFINITION] [--target TRIPLE]` | Writes the lowered CoreIR an entry reaches, its debug map and its source text to one [debug bundle](../debug-bundle.md), and prints the entry's code revision and `FILE`. A refused package exits 2 and writes no file. |

## Optimize commands

These read and replace the machine code of one compiled function, for x86-64 Linux release
builds.

| Command | Result |
|---|---|
| `hirsel optimize extract PACKAGE MODULE.FUNCTION[@INSTANCE] --release -o DRAFT [--json]` | Compiles the program as `hirsel build --release` does, and writes the function's code to the new directory `DRAFT`. It takes the build's `--entry`, `--grant`, `--dir`, `--package-store`, `--locked`, `--offline` and `--frozen`. It reads and writes no cache. |
| `hirsel optimize extract --recipe HASH MODULE.FUNCTION[@INSTANCE] --code-store DIR -o DRAFT [--runtime FILE] [--json]` | Does the same for a published recipe, built as `hirsel build --recipe` builds it, and says which [plan](cli.md#selected-assembly-for-a-recipe) that was. |
| `hirsel optimize inspect DRAFT [--json]` | Shows which function the draft is of, and whether its edited code can be used. It writes nothing. |
| `hirsel optimize select DRAFT [--proof FILE] -o SELECTION [--json]` | Writes the edited code to `SELECTION`, for [`hirsel build --selection`](cli.md#selected-assembly). An unchanged draft and code that can't be used exit 1 and write no file. |
| `hirsel optimize pack EXPORT --shared EXPORT -o PROOF [--json]` | Writes a Lean export as [a proof](#the-files-of-a-proof) for `--proof`. `--shared` names the export that every such proof starts with. |
| `hirsel optimize fetch PROOF --from PLACE [--json]` | Gets the [missing or damaged parts](#getting-the-parts-of-a-proof) of a proof from a directory or an `https://` URL. |
| `hirsel optimize compare --before FILE --after FILE --function NAME [--json]` | Compares the value that `NAME` returns in two source files for every input. Reads both files, needs no package and writes nothing. |

`extract` needs a function with code of its own. It refuses one that the program doesn't use and
one that is only embedded in its callers, and says which it is.
When a generic function has several instances, it lists them: add `@` and the start of the
instance's digest to choose one.

A draft has two files, and `evidence.json` for a function that [a proof](#code-with-a-lean-proof)
could be about. `baseline` holds the compiler's code, the lowered body, and what they
depend on. Leave it as it is. `function.s` is the same code as text, with labels in place of
branch distances and the source place of each part, and is yours to edit. An unchanged
`function.s` gives back the compiler's code byte for byte.

You can edit it in two ways:

- **Choose another encoding.** Change `dword` to `byte` on an operand that fits in a signed byte, or
  `near` to `short` on a branch whose label is in reach. This works on any function, with calls,
  loops and failure sites. The compiler makes its own code again with that choice, and moves
  the rest to match.
- **Write other code**, up to a whole new algorithm. It doesn't have to be code the compiler could
  make. The compiler decodes its bytes and compares them with the lowered body for every value of
  the arguments and of the registers. It requires the same result, the same failure from the same
  place, and the same preserved registers and stack. It either proves this, gives an input for
  which the code differs, or says which part it can't decide. Undecided code is refused.

The built-in equivalence check has these limits.

- **The function** takes its arguments in registers, as integers and `Bool`s, and returns one. It
  calls nothing, reads and writes no memory, and has no loop. It may fail through checked
  arithmetic, a narrowing conversion, a division by zero or the unwrap of a `None`. A failure
  with details of its own, such as that of `assert`, is not supported.
- **The code** uses the general registers and forward jumps, with no memory, stack or calls.
  It can use moves, `lea`, arithmetic, logic, shifts, rotates, multiplication, `cmov`, `setcc`,
  bit tests, bit scans, `bswap` and `xchg`. Any other instruction is refused, including
  division and those that need a processor feature beyond the target's.
- **The proof** has a fixed amount of work. A product of two wide unknown values, or a division by
  a large constant, can need more, and is then undecided.
- **The records** after `; data` in `function.s` say where a failure came from, and have to stay as
  they are. New code leaves a failure with `rax` 0 and `rdx` the address of its record times 256
  plus the cause: 1 for overflow, 8 for division by zero. `lea rdx, [rel .D1]` gives the address of
  the record at `.D1`.

Code that the compiler can't decide may still be used with a proof from Lean.

```console
$ hirsel optimize extract app bits.is_power_of_two --release -o draft
$ $EDITOR draft/function.s
$ hirsel optimize inspect draft
bits.is_power_of_two: 34 bytes to 19 (x86-64 translation validation v1: every argument and every register at entry)
$ hirsel optimize select draft -o power.selection
$ hirsel build app --release --selection power.selection -o app.bin
```

### Code with a Lean proof

`--proof FILE` uses the edited code because of a theorem, and not the compiler's own check. The
theorem has to say that exactly these bytes may stand for each function of this name that computes
what this one does:

```lean
load_subject subject "evidence.json" "bits.is_power_of_two"
theorem mine : HirselMachine.Implements subject "bits.is_power_of_two" (.words 1) "bool" [72, 141, …]
```

`load_subject` reads what the function computes from the draft's `evidence.json`. `FILE` is what
`hirsel optimize pack` makes of the Lean export of the whole proof.
[Machine code that may replace a checked definition](../../proofs/machine/README.md) defines
`Implements` and shows how to write and export a proof. Two input conventions are supported.

- `.words n` takes up to six `u64`s, returns a number or `Bool` in a register and never fails.
- `.bytes` takes a borrowed `Bytes` and a `u8` in a non-waiting `noalloc` leaf. The result is the
  first matching index, or the length on a miss. A Hirsel wrapper checks any slice bounds.
  The [scan example](../../proofs/machine/README.md#a-borrowed-byte-search) proves a loop with
  in-range loads. A new implementation of this kernel requires `--proof`. The built-in check
  cannot establish it.

Hirsel applies the theorem to the function as it is compiled now, and has the result checked with the
proof: that the definition is valid, that it computes what the theorem is about, and that the bytes
may therefore stand for it. A proof still holds after the function moved in its file or a comment
changed. It doesn't after a change in what the function computes, its name, its signature or the
target.

```console
$ hirsel optimize pack proof.ndjson --shared shared.ndjson -o power.proof
$ hirsel optimize select draft --proof power.proof -o power.selection
$ hirsel build app --release --selection power.selection --proof power.proof -o app.bin
```

This needs [Doppio](https://github.com/leanprover/doppio), the proof checker, in the toolchain.
[Offline Recheck](../checked-ir-verification.md#offline-recheck-hirsel-verify---recheck) shows how
to stage one with it. `hirsel update` keeps the proof
[with the selection](#machine-code-with-a-lean-proof).

A proof that Doppio rejects, or that is about something else, exits 1. If a part of the proof is
missing or damaged, or Doppio is missing, declines the proof, runs out of memory or is stopped,
nobody knows whether the proof holds. That exits 3, names the proof, and uses neither the edited
code nor the compiler's own.

#### The files of a proof

The export of one proof is about 70 MB, and nearly all of it is the same for every function: what
the checked IR and the processor mean, and lemmas about them. So a proof is several files:

| File | Place | Size |
| --- | --- | --- |
| The proof, a text that lists its parts | Where `-o` puts it | Under 2 KB |
| Its own parts | Beside the proof | 100 KB to 1 MB together |
| The shared parts | `machine-proofs` in the [user cache](cli.md#portable-compilation-cache) | 5 MB, once for all proofs |

```stdout
hirsel machine proof v1
shared 60665954 7c25aebac5427337162e133d34f31b2dc0871aea18931374259b24ab530b48e1
shared 6312363 SHA256
own 627855 SHA256
own 357854 SHA256
```

The parts, in this order, are the export. Each line has a part's length and the SHA-256 of its bytes
before compression. The part's file has that SHA-256 as its name and is one Zstandard file of those
bytes, whatever compressed it. The first part is always the statement that this toolchain accepts. An
export may have 256 MiB, and a part that is not shared 4 MiB.

A selection names a proof by the SHA-256 of its text, which fixes all the parts. A build puts the
export together again from files with exactly those bytes, and Doppio checks all of it each time.
Nothing remembers that a proof was once accepted.

#### Getting the parts of a proof

A build looks for each part beside the proof, and then for a shared one in the cache. It never uses
the network for a part: if one is missing or damaged, it fails and names it. Then name a place that
has the part:

```console
$ hirsel optimize fetch power.proof --from https://proofs.example.test/lean
power.proof: fetched 2 of 4 parts, 5182916 bytes
```

`PLACE` is a directory, or an `https://` URL without redirects, that has each part under its SHA-256.
`fetch` asks only for the parts that you don't have, checks the bytes of each, and puts shared parts in
the cache and the others beside the proof. With every part here it uses no network, and it never uses
it while `HIRSEL_OFFLINE` is `1`. A proof can't name a place itself.

- **For colleagues or CI**, copy the files of the shared parts from the cache to any directory or static
  server. They hold public material only. The parts of your own hold your function's checked definition and your
  proof, so keep them, with the proof, where your source is.
- **To send a proof as one directory**, copy the shared parts beside it too.
- **To make the shared parts again**, export them from the same Lean sources. The names stay the same.
  `hirsel cache clean` removes them from the cache.

Library authors and compiler developers use the same operations from
`local/hirsel_compiler`: `native.request_assembly` and `native.assembly_outcome` extract or
apply, and `assembly.listing`, `assembly.propose` and `assembly.select` read a draft and check it.

## Tape commands

`verify`, `inspect`, `prune` and `export` read an existing tape offline and run no program.
Every tape is [credential-bearing](../recording.md#credentials), pruned and exported copies
included.
`TAPE` and `FILE` are paths below the working directory. An absolute path, or one that leaves
the directory with `..`, is refused with exit 2 before any file is written.

| Command | Result |
|---|---|
| `hirsel tape capture GROUP --for DURATION [--context NAME] [--json]` | Exits 75 with `there is no recording runtime entry for capture` and contacts no host. On a recording-capable runtime it requests one recorded serving start on the pinned host. `GROUP` may include an incarnation. The duration is positive and begins at Ready. On success the CLI saves the complete sealed tape to a new owner-only file and reports its path, including in JSON. A refusal or interrupted transfer publishes no file. See [Targeted capture](launch.md#targeted-capture). |
| `hirsel tape export TAPE --key-file FILE --out FILE [--json]` | Creates a [sealed tape](../recording.md#credentials) under the 32-byte key in `--key-file`. |
| `hirsel tape inspect TAPE [--include-credentials] [--out FILE] [--key-file FILE] [--json]` | Shows the units, frame counts by kind and sizes of a recording, never its recorded bytes. `--include-credentials` needs `--out` and adds every recorded byte to that private file. |
| `hirsel tape prune TAPE --out FILE [--drop-unit UNIT]... [--keep-last-epochs N] [--key-file FILE] [--json]` | Prunes finished child streams into 40-byte `PRUNED` tombstones with transitive `BLOB_STREAM` garbage collection on raw or sealed (`.htseal`) recordings, publishing an unsealed copy atomically without clobbering `FILE` ([bounded epoch-unit recordings](../recording.md#bounded-epoch-unit-recordings)). Refuses to drop `root`, opaque units, or unfinished/truncated streams, and refuses a cut, damaged or violated recording (exit `2`). |
| `hirsel tape replay FILE [--candidate DIR] [--entry NAME] [--outputs DIR] [--json]` | Runs the retained image of a `hirsel run --record` or `hirsel test --record` tape with its recorded observations and no program grants ([desk replay](../recording.md#desk-replay)). `--candidate` builds the package in `DIR` and replays the tape of a `hirsel run --record` in it. `--outputs` writes what it printed to a new directory ([export](../recording.md#export-replayed-output)). |
| `hirsel tape verify TAPE [--key-file FILE] [--json]` | Verifies block, `BLOB_STREAM` SHA-256, and cross-unit history consistency (`C1`–`C7`) offline on raw or sealed (`.htseal`) recordings without executing guest code or printing payload bytes ([offline verification](../recording.md#offline-verification)). Exits `0` when Consistent, `1` when Violated (intact evidence of a contradiction) or Incomplete (truncated, unreadable, opaque or pruned history leaves checks unproven) with minimal redacted witnesses and gaps, and `2` on refusal (missing file, unreadable header, unsupported version or unknown frame). |

## Debug commands

`hirsel debug show`, `step` and `find` move through a recorded run one recorded event at a time
([Debugging a tape](../recording.md#debugging-a-tape)). `TAPE` is an unsealed `hirsel run --record`
or `hirsel test --record` tape. Each call first replays it as `hirsel tape replay` does, with its retained image and no
program grants, and answers only when that replay is `Sealed`. `--state DIR` and `--entry` mean what
they mean there. No form attaches to a process, assigns a value or issues a provider operation.

| Form | Does |
|---|---|
| `hirsel debug show TAPE [MOMENT]` | Shows the frame at `MOMENT`, the state of each task of its unit after it and the unit's helpers so far. Without `MOMENT` it shows the last failure of `root`, or the end of `root` when nothing failed. |
| `hirsel debug step TAPE MOMENT in\|over\|continue [--back]` | Moves from `MOMENT` and shows where it lands. `in` moves to the next frame of the unit, `over` to the next frame of the same task, `continue` to the next failure or the end of the unit. `--back` reverses each. |
| `hirsel debug find TAPE (--failure \| --frame OP) [--from MOMENT] [--to MOMENT] [--show [--back]]` | Lists every moment that answers, in unit order. `OP` is a frame kind, an operation name or an operation code. `--from` and `--to` are inclusive, restrict the search to their unit and must name the same one. |

`find --show` gives the full `show` answer at each match in one replay. With `--json` each
entry of `matches` is the corresponding `show` object. `--back` with `--show` lists those
answers last to first within each unit. Unit order and the meaning of the bounds stay the same.

On a consistent recording, `show`, `step` and `find --show` give an `ISSUE` frame a
`frame.delivery` moment. It names the `DONE` for the same task's outstanding operation,
including an error or abort, or the `TAKE` settlement that names a waiting send's issue.
The delivery's `frame.issued` points back. Both moments belong to the same unit and the
other end can lie outside the search bounds. An immediate `OP` has no separate delivery.
`WAKE` and `CANCEL` do not complete an issue.

`show`, `step` and `find --show` also name the producer of a frame when the verifier
matched one in a consistent recording. In JSON, the optional `producer` object has
`kind` and `moment`. That moment can belong to another unit of the same tape.

| Frame shown | Producer kind | Target |
|---|---|---|
| Helper entry | `spawn` | Its parent's spawn operation |
| Take of a helper result or failure | `helper end` | That helper's final frame |
| Take of a connection item | `send` | The accepted send, matched by sender, receiver, connection and sequence |
| Read of a posted version after version 1 | `publication` | The publication of that register and version |

Other frames, including initial versions, have no `producer` field. An incomplete
verification supplies no links. A link identifies a recorded operation. It does not give a
total order across units or explain why a task chose a value.

Each form also takes `[--state DIR] [--entry DEFINITION] [--include-credentials] [--json]`.

`MOMENT` is `UNIT@N` or `TAPE-ID:UNIT@N` ([moments](../recording.md#moments)); `UNIT@N+0` is the
same moment and any other `+K` is refused. A failure is an operation answered with an error, a
helper that failed as its owner takes it, a unit that ended in a failure, or a nonzero exit status
of the program.

Recorded bytes are printed as their length and xxh3-64 digest. Error tags, failure kinds, exit
statuses, operations and lengths are printed as they are. `--include-credentials` prints the
recorded bytes in hexadecimal instead. With `--json`, `show` and `step` print one object with
`moment`, `exact`, `bound`, `tape_id`, `last`, `frame`, `tasks`, `helpers` and the optional `producer`.
`find` prints
`exact`, `bound` and `matches`. `exact` is true and `bound` null, because the replay was sealed.

`hirsel debug diff TAPE-A TAPE-B [--state DIR] [--entry DEFINITION] [--json]` compares two
sealed replays. The optional state and entry apply to both. The command always redacts bytes
and refuses `--include-credentials`. For a candidate package use `hirsel tape replay TAPE --candidate DIR`.

The comparison pairs units by spawn path and frames by position within each path. It
compares the complete decoded fields, including request and answer bytes. The JSON object
has `exact: true`, `bound: null`, `left_id`, `right_id`, `different` and `units`. Each unit has
a `kind` of `equal`, `changed`, `left_only` or `right_only`. For paired units `equal_prefix`
counts equal frames before the first difference, or all frames on equality. The first
helper frame is its entry at position zero. The root entry is outside the frame count.
The `fields` array names the differences at that position, including changes in operation,
flags or event gap. Each present side gives its `last` moment and, when there is a
difference, a tape-qualified `moment` and redacted `frame` for `debug show`. An unpaired
unit has a null prefix and a null absent side. Its present side points to its first frame.

Different files claiming the same tape ID are refused. Partial or unverified histories
give no comparison. Equal frames establish only equality of recorded events. This says
nothing about changes of source, internal values or relative timing across units.

| Exit status | Meaning |
|---|---|
| 0 | Done. |
| 1 | Two recordings differ, no moment answers, a step would leave the unit, or a replay was not sealed. An unsealed replay prints only the verdict `hirsel tape replay` prints. |
| 2 | Usage, a refused tape, or a moment the tape does not have. |

### Source-level debugging

Specified; not built. `hirsel debug TAPE`<!-- doc-ref: planned --> replays a tape on the reference evaluator and
shows the recorded run between its frames, at source lines and with the values in scope. A sealed
tape needs `--key-file`. `MOMENT` is `UNIT@N+K`.

| Form | Does |
|---|---|
| `hirsel debug TAPE [--unit NAME] [--at MOMENT] [--state DIR] [--bundle PATH] [--anchors DIR]`<!-- doc-ref: planned --> | Opens an interactive session at the last failure before the [exactness bound](../recording.md#what-a-session-shows), or at the earlier of the bound and the verdict position when there is none. `--at`<!-- doc-ref: planned --> opens at a moment. `--state DIR` names the release store desk replay uses and `--bundle PATH`<!-- doc-ref: planned --> a [debug bundle](../recording.md#the-debug-bundle). `--anchors DIR`<!-- doc-ref: planned --> reads anchors written earlier. |
| `hirsel debug dap`<!-- doc-ref: planned --> | Serves the Debug Adapter Protocol on standard input and output. `launch` is the only start request. |
| `show TAPE [MOMENT] --json`, not built | Adds the stack, the bindings in scope and the Store head as `version:BRANCH,V`. |
| `step TAPE MOMENT in|over|out|continue [--back] [--break LOC]... --json`, not built | Steps by statement and adds `out`. `continue` also stops at a `--break`<!-- doc-ref: planned --> location `FILE:LINE`, the exactness bound or the verdict position. |
| `find TAPE QUESTION [--probe EXPR] --json`, not built | Adds the source questions below. `--probe EXPR`<!-- doc-ref: planned --> adds the value of a pure expression at each moment. |
| `hirsel debug diff TAPE (--candidate DIR\|BUNDLE \| TAPE-B) [--json]`<!-- doc-ref: planned --> | Extends frame comparison to source moments and candidate revisions. Prints the first moment either run enters changed code and the diverging frame of each. The candidate kind and position agree with `hirsel tape replay --candidate`. `--candidate IMAGE` is refused and names that command. |
| `hirsel debug note TAPE MOMENT TEXT`<!-- doc-ref: planned --> | Appends the moment and one line of text to the tape's notes file. |
| `hirsel debug anchors TAPE [--unit NAME] [--out DIR]`<!-- doc-ref: planned --> | Replays the unit on a capture build and writes its [anchors](../recording.md#native-fast-forward) to `DIR`. |

`QUESTION` is also one of:

| Question | Answers |
|---|---|
| `--line FILE:LINE`<!-- doc-ref: planned --> | Every moment the statement started. |
| `--call FN`<!-- doc-ref: planned --> | Every entry of the function with its arguments, and the moment and value of its return. |
| `--write PLACE --before MOMENT`<!-- doc-ref: planned --> | The last write to the place before the moment. |
| `--row COLLECTION KEY`<!-- doc-ref: planned --> | Each commit that changed the row, with the source line that made the change. |

Each `--json` form is one call that holds no state between calls. `exact` says whether the moment
lies before the [exactness bound](../recording.md#what-a-session-shows), and `bound` is that bound or
null. With output piped, each value is printed as its type, shape and xxh3-64 digest unless
`--include-credentials` is given ([credentials](../recording.md#credentials-in-a-session)).

An interactive session takes `continue`, `step`, `next` and `finish`, each with a `reverse-`
form, and `break`, `watch`, `print`, `where`, `seek MOMENT` and `who PLACE`.

`hirsel debug dap`<!-- doc-ref: planned --> advertises conditional and hit-count breakpoints, logpoints, step back,
data breakpoints, restart frame, stepping granularity, evaluation for hovers, one exception
filter for each failure kind with exception details, sources served from the bundle, cancel
and terminate. It does not advertise set-variable, set-expression or attach. A DAP thread is
a task, named `UNIT:TASK`, and a step moves that task's unit only. The launch arguments are
`tape` (a path), `stopAt` (`failure`, `entry` or a moment) and an optional `keyFile` path; a
key is never an argument. The custom requests `hirsel/reverseStepOut`, `hirsel/seek`,
`hirsel/timeline`, `hirsel/lastWrite` and `hirsel/storeAt`, and the event `hirsel/moment` on
every stop, extend it. The debug-console commands `/rfin`, `/seek`, `/who` and `/store` make
the same requests.

In these forms a `Diverged`, `Truncated`, `Damaged` or `Corrupt` replay is still a result with exit
status 0: its verdict and bound are in the output. Status 1 also means no tape for `--last`<!-- doc-ref: planned -->
or a `debug diff`<!-- doc-ref: planned --> whose runs differ, and status 2 also a
[refused request](../recording.md#what-a-session-refuses) with its reason on stderr.

## Store commands

Directory Store commands grant the installed `store_tool` the source and destination directories. `inspect`, `stats` and `rows` grant the installed `store_desk` the source directory read-only and read through the desk's frames ([STORE-SPEC §15.9](../../core/programs/store/STORE-SPEC.md#159-store-desk)). [STORE-SPEC §15](../../core/programs/store/STORE-SPEC.md) has the full contract.

| Form | Does |
|---|---|
| `hirsel store custody-init (--custody DIR \| --state DIR) --deployment ID --tenant ID [--recipient HEX]... [--json]` | creates the host-sealed checkpoint key and epoch 1 ML-KEM-1024 opener key inside `DIR/sealed/` and writes `DIR/backup/custody.json` with the public signer and recipients; never prints private bytes |
| `hirsel store custody-recipient (--custody DIR \| --state DIR) [--epoch N] [--recipient HEX]... [--json]` | creates a new epoch ML-KEM-1024 opener key inside `DIR/sealed/` and advances `DIR/backup/custody.json` to that epoch and recipient list; never prints private bytes |
| `hirsel store purge DIR [--dry-run]` | Checks a stopped Directory under the existing lock. Dry inspection writes nothing. A full pass reclaims obsolete packs and journal bytes, then checks the result. |
| `hirsel store backup DIR TARGET --custody C --clean` | Reclaims a private copy before sealing it for restore. Requires a new or empty target and a stopped Directory. |
| `hirsel store backup DIR TARGET --custody C` | locks the offline store at `DIR`, captures and checks its recovered head into private scratch, seals it into the empty directory `TARGET` under `C`'s checkpoint key and recipients, advances `C`'s anchor, deletes the scratch capture, and prints `backup <store id> head <H> pointer <sequence>:<digest>` (or repeats only the anchor step when `TARGET` already holds a backup that verifies under `C`) |
| `hirsel store backup --state DIR --group NAME[@INCARNATION] TARGET [--custody C]` | backs up a served group through its running host without stopping the serving place (or offline when the group is cold), seals the capture into `TARGET` using `C` (defaulting to `DIR`), advances the anchor, deletes the capture, and prints `backup <store id> head <H> pointer <sequence>:<digest>` |
| `hirsel store restore --from SOURCE --target SELECTOR --to DEST [--custody C] [--pointer POINTER] [--plan] [--json]` | verifies a sealed backup under `C`'s restore grant (requiring `C`'s anchor for its Store unless `--pointer SEQUENCE:DIGEST` names that exact backup) and resolves the selector. With `--plan` it verifies the selected boundary in private scratch, prints the plan and exits 0 without creating or writing `DEST`. Without `--plan`, a local sealed backup restore needs the same custody grant and publishes the planned boundary as a fresh child into `DEST`, which must be absent or empty; an occupied `DEST` is refused unchanged ([STORE-SPEC §15.4](../../core/programs/store/STORE-SPEC.md#154-hirsel-store-backup-and-hirsel-store-restore)). The native CLI publishes a local sealed Directory only. Use `--context` on the subsequent `host adopt` command. |
| `hirsel store inspect SOURCE [--at SELECTOR] [--schema]` | opens the store read-only beside a live writer and prints its identity and head, then each table and index with its state, revision and exact row count. `--schema` prints every retained value schema as generated declarations |
| `hirsel store stats SOURCE [--at SELECTOR] [--memory BYTES] [--values]` | the `inspect` lines with each collection's charged bytes, plus the journal's segments and bytes, the last complete scrub round, the account at the cut, pins and pack rows. A directory at `latest` is read as one streamed capture that holds no rows, in the memory that capture needs (`store.capture_need`). `--memory BYTES` is a ceiling on that need: below it the command is refused `Memory(requested: BYTES, minimum: M)` before any line is printed. `--values` (a directory at `latest` only) walks each table's row tree and adds `values table NAME: K of N out of line`, the rows whose value encoding is longer than `store.INLINE_VALUE_MAX` (1,022 bytes), and a `note:` line for a Tiered table where most are, since each such value is its own pager frame |
| `hirsel store rows SOURCE COLLECTION [--at SELECTOR] [--key KEY] [--lo KEY] [--hi KEY] [--limit N] [--json]` | prints the collection's rows in key order from `--lo` (inclusive) to `--hi` (exclusive), or the one row at `--key`, as `KEY VALUE` lines. An integer, `bool` or `String` key is written as its value, any other as `0x` hex. With `--limit N` it stops after N rows and prints `next KEY` to continue from. `--json` prints one [envelope](cli.md#machine-output): `result.rows` holds a `key` and `value` object per row and `result.next` the key to continue from, or `null` |
| `hirsel store diff SOURCE (--from SELECTOR --to SELECTOR \| --last) [COLLECTION] [--kind added\|removed\|changed] [--explain] [--json]` | prints the rows that differ between two boundaries, in COLLECTION or in every collection, as `added KEY VALUE`, `removed KEY VALUE`, `changed KEY FROM TO` and `schema KEY FROM_NUMBER TO_NUMBER VALUE` lines. `--explain` first prints `plan changes` (shared replay, O(k log n)) or `plan merge` (two key-ordered scans). `--kind` keeps one kind; `changed` includes `schema`. A reversed pair prints the reverse diff. `--json` puts the changes in `result.changes` |
| `hirsel store export SOURCE [COLLECTION…] [--state DIR \| --context NAME] [--at SELECTOR] --format jsonl\|csv\|parquet --out DIR [--since MANIFEST] [--json]` | exports all selected collections at one read-only boundary into the new directory `DIR` with `manifest.json`. Reserved `hirsel.*` collections are exported only when named. JSONL writes lossless `{"key":..,"value":..}` lines where named variants use `{"Variant":{"field":..}}`, positional variants use `{"Variant":[fields]}`, `u64` and `i64` are decimal strings, and bytes are base64. CSV and Parquet flatten nested records into dotted columns, optional fields into nullable columns, sums into a `$tag` column plus nullable payload columns (`value.Variant.field` or `value.Variant.0`), and `List`/`Map` values into JSON text columns. `--json` prints one envelope whose `result` is `manifest.json` |
| `hirsel store horizon SOURCE [--state DIR]` | read-only inspection of logical holds and physical storage for `SOURCE` (a store directory, `group:NAME[@INCARNATION]` with `--state DIR`, or `@PROFILE.json` for a Bucket Place) and the earliest instant (in milliseconds since the epoch) at which all of them have let go: the HORIZON policy and its live residuals, retirement receipts, live pins and forks, recording tapes and host recording pins (when `--state DIR` is supplied), CAC-4 incident and publication holds in `hirsel.publications`, and the bucket-versioning check. Reports obsolete Directory pack and journal bytes separately. Never writes or deletes. Issues zero Bucket LISTs. Prints `horizon: <ms>`, `horizon: no logical holds observed`, `horizon: unbounded (<holders>)`, or `horizon: refused (<reason>)` with exit 1 (or 75 on an unanswered bucket inspection) when a versioned bucket has no covering noncurrent-version expiry rule or cannot be inspected |
| `hirsel store rehearse DIR --release EXE [--json]` | Runs the candidate migration on a private copy of the offline store and prints its evolution plan: each step, a `refuse` line for each refusal, and the `rollback:` line. |
| `hirsel store rehearse --snapshot FILE --release EXE [--json]` | Prints the candidate's evolution plan against a catalog snapshot instead of a store, with no `store sizes` line. A Unique conflict and a backfill's counts are decided by rows, so it reports no SE301 and reads and writes 0. |
| `hirsel store snapshot [DIR] --release EXE -o FILE` | Writes the catalog snapshot (catalog rows and row counts, no row) of a private copy of the offline store at DIR, or with no DIR of the release's own schema on an empty store, to FILE. |
| `hirsel store snapshot --state DIR --group NAME[@INCARNATION] -o FILE` | Writes the catalog snapshot of a served group's store, taken by its running serving place at its Store's head while it serves, to FILE. A cold group is refused with its store directory; a deploy or backup in flight is refused Busy. |
| `hirsel store verify DIR` | scrubs a copy of the store and prints each fault |
| `hirsel store verify DIR --release EXE` | on a copy, declares the release's schema, scrubs, and checks every Public index against its table under the release's extractors; prints each changed revision, fault and wrong entry; changes nothing |
| `hirsel store scrub DIR` | checks the stopped Directory in place under LOCK. Prints the pack bytes, reachable pages and journal bytes examined on success. A corrupt file gives its name and offset and exit 1. A held writer gives exit 75. |
| `hirsel store repair DIR --release EXE` | on DIR itself: demotes each index with a wrong entry and builds every index to the end; refuses while a deploy's export lease is held |
| `hirsel store repair DIR --from SRC --custody C [--pointer POINTER]` | on DIR itself: a repairing open with the sealed backup `SRC` read under `C`'s restore grant (and optional `--pointer`) as its source, then close; prints `repair N packs`, and exits nonzero with the fault when `SRC` holds no verifying copy of a damaged pack; a damaged checkpoint index is rebuilt and needs no copy (STORE-SPEC §15.6) |

### Admit a restored Directory

On the replacement host, publish the local sealed backup into the new group's
directory. Use relative Store paths from the working directory. Save the complete
JSON reply outside the child. Select a saved context for the replacement host.

```sh
hirsel store restore --from sealed --target latest --to replacement/groups/ledger --custody custody --json > restore.json
hirsel login replacement --local
hirsel host adopt @restore.json --as app --assembly "$ASSEMBLY" --context local --plan --json > adoption.json
hirsel op inspect @adoption.json
hirsel host adopt @restore.json --as app --assembly "$ASSEMBLY" --context local --wait --json
```

The example assumes a running replacement host and an App at `app` with one
independent hosted Place named `ledger`. `--as` also accepts an explicit composition
file. Use `--package-store DIR` to resolve packages and the same release settings,
recipe bindings and `--code-store DIR` used for deployment. Set `ASSEMBLY` to
the original group's `result.assembly` from `hirsel status --group ledger --json`.
The pin is required for unactivated children and releases with no recorded
executable digest. The host checks it against the rebuilt assembly.

Only the v2 `store restore` submit reply with exit zero, `Applied` and `committed`
identifies a published child. The CLI checks the absolute `result.destination`
against the selected host's `STATE/groups/LEAF`, opens that Directory with the
expected StoreId, and verifies its recorded parent, attempt, boundary, branch,
versions, timestamps and release selection. A local restore plan cannot be adopted.

The creation plan is pinned to the host Catalog and the checked release. Applying
it supplies the requested source or code objects. A new admission decision returns
exit 75 and `AwaitDecision`. Review the operation and approve its exact digest as
described in the [Store recovery runbook](../ops/store-recovery-runbook.md).
An installed adoption reports the group, incarnation, birth, serving generation,
StoreId, activation, assembly, release binding and health.

For offline replay of served calls, see
[Recording a serving Place](../recording.md#recording-a-serving-place).

A group name can be reused, so `NAME@INCARNATION` binds a command to one birth of it. When
another incarnation holds the name, reads, `snapshot`, `backup` and `horizon` refuse before
any byte of its Store is used. If a reply to `store backup` is lost, run the same command
again: a `TARGET` that already holds a committed backup answers with that backup.

The native command line does not serve `dev[:DIR]` or `@PROFILE.json` sources.
`store restore --context` validates the context and refuses remote publication.
It never falls back to local paths. Use the local restore and admission sequence above.

Local paths (`DIR`, `DEST`, `EXE`, `--state`, `--custody` and other file operands) lie below the
working directory. An absolute path, or one that leaves the directory with `..`, is refused with
`the path must stay inside the working directory`. Only the read-only `SOURCE` of `inspect`,
`stats` and `rows` may be absolute.

SOURCE is a store directory, a Bucket Place (`@place.json`, serving or retired, read through the §15.3 Replay mount with the Place's read-only credential and never written), `group:NAME[@INCARNATION]` for the store of a group a host serves, or `dev[:DIR]` for the live Place served by a local `hirsel dev` session (defaulting to `.`). A hosted `group:` source takes `--state DIR` on the host or `--context NAME`, the selectors `status` and `logs` take, and reads through the host's operator socket ([RUNNER-SPEC §14.13](../../core/programs/runner/RUNNER-SPEC.md#1413-the-host-desk-service)): only the host's operator can, every command reads one pinned snapshot of the serving Place's head, and a pin unused for `place.desk.lease_ms`, or older than `place.desk.pin_ms`, is refused with `SnapshotExpired`. Each read is a `DeskRead` event in `hirsel logs`, with counts and no row. A cold group is refused with its store directory, which is then the SOURCE. A `dev[:DIR]` source reads through the `hirsel dev` UID-checked control socket over the same six read-only frames and credential/reserved-table redaction, and supports `--at version:BRANCH,V` and `--at at:BRANCH,MS` against the session's bounded in-memory history of captured Store states ([`host.dev.desk.timeline_bytes`](../launch-settings.md#host-dev-desk-timeline-bytes)), which outlives Place restarts until a restore or reset. Only branch 0 is captured. A version the history never captured between two neighbours is refused with `Gap` when a capture was lost there and `VersionAbsent` otherwise, and a held historical read keeps its state from eviction for at most 60 seconds unused and 10 minutes in all, during which captures that do not fit are recorded as gaps. `store diff dev[:DIR]` compares two boundaries of that history (`version:V` is short for `version:0,V`), and `--last`, which only a `dev` source takes, compares the commit before the head with the head. Both boundaries are pinned before any row is read, and a boundary older than the timeline holds is refused with `BelowFloor` naming the oldest version it still holds, so no partial diff is printed. No form writes a row.

SELECTOR is `latest`, `version:BRANCH,V`, `at:BRANCH,MS` or
`boundary:TOKEN`; `MS` is milliseconds since the epoch or
an RFC 3339 instant no finer than a millisecond. On a Bucket Place source (`@place.json`), only a selector that resolves `Present` is read through the Replay mount; any other outcome exits 1 with `hirsel store: refused: OUTCOME` (`Past`, `Future`, `BelowFloor`, `NoData`, `VersionAbsent` or `InGap`) and nearest valid boundaries (`before`/`after`) without reading rows, and `diff` and `export --since` work across retained boundaries. A Directory source and a hosted `group:` source have no history window: they answer `latest` only and refuse any historical selector or `--since` with `hirsel store: refused: NoWindow` ([STORE-SPEC §15.9](../../core/programs/store/STORE-SPEC.md#159-store-desk)). On a `dev` source, `version:` and `at:` resolve against the in-memory session history, while `boundary:` and `--since` refuse `NoWindow`; no verb rounds a time or falls back to `latest`.

`stats` takes its sizes from a prepared Describe capture, bounded by its computed need inside the
helper's [build-time root allowance](../operator-settings.md#build-store-tool-root-bytes); a
refusal prints `hirsel store: refused: NAME`.

Run `hirsel store purge DIR --dry-run` with the writer stopped. Read the logical holds and the separate counts for obsolete frames, blobs, retired journal data and replay. The blob count is included in the pack count. Run `hirsel store purge DIR` even if a pin, fork or publication hold protects another view. It reclaims unrelated data. Only a verified pass reports that no other obsolete frames or journal bytes remain. Release only holds you intend to give up. Current stream replay, saved replies and keyed claims can contain copies of deleted values. The command reports these rows and keeps them available for retries. If interrupted, repeat the command against the same directory. It continues from the installed checkpoint.

| Purge exit | Meaning |
|---|---|
| 0 | Verified Directory, possibly with current replay or claim rows, or successful dry inspection. A dry run can report pending work. |
| 1 | Operational error or corrupt Store. |
| 2 | Invalid command or arguments. |
| 3 | Physical state indeterminate. Inspect the reported file, boundary or memory limit before retrying. |
| 4 | A named pin, fork, publication or lease remains. A dry run names the holds without writing. An active writer or lock prevents any change. The output says when all other obsolete bytes have been reclaimed. |

The default backup is exact for offset-based repair and may contain deleted bytes. The stopped tool reports the kind and obsolete byte counts for an exact copy when known. With `--clean`, it preserves required state including pinned views, forks, projector results and saved replies. Pack offsets and the journal boundary can change. The kind is not stored. `horizon` inspects a verified plaintext capture by content. A sealed backup requires custody to open it. For an already completed backup, omit `--clean` to retry only the anchor step.

Purge covers the Directory's managed files. A separate Store sharing a pack can still read its own copy. No command here clears external caches, earlier backups, filesystem slack, snapshots or physical media. Bucket Stores use their own retention and object lifecycle policies.

`hirsel store horizon SOURCE [--state DIR]` inspects one Store lineage read-only and prints observed logical holders and their release horizon ([STORE-SPEC §15.6](../../core/programs/store/STORE-SPEC.md#156-hirsel-store-inspect-stats-verify-and-repair-store-14-v2127)). For a Bucket Place (`@PROFILE.json`, using `HIRSEL_BUCKET_*` or `HIRSEL_RESTORE_BUCKET_*` credentials), it checks bucket versioning and noncurrent-version lifecycle rules and reads `head`, the CHECKPOINT entry, the MANIFEST, and any retirement receipt strictly by name with zero `LIST` calls. Pass `--state DIR` to include host recording pins (`STATE/catalog`'s `platform.pins`) and on-disk `STATE/tapes/*.tape` files; recording pins, Fleet's `retired_at_ms` / uninstalled policy revisions, and in-memory process-local leases cannot be read from `SOURCE` alone. On a versioned bucket without a covering noncurrent-version expiry rule (or an uninspectable bucket), it prints the refusal and no instant, exiting 1 (or 75 if the bucket inspection did not answer).

For a Directory Store, read the physical byte counts separately from the logical release time. Obsolete pack bytes include unreachable data frames and their envelopes. Obsolete journal bytes include retired segments and tails beyond the replay boundary. Replay can still contain superseded values. Unlisted packs, temporary files, quarantined files and changes during the scan can make the physical state unknown. The report does not inspect individual values in reachable pages, other Stores, external caches, earlier backups, filesystem slack or device storage. Bucket inspection lists logical holds and leaves physical state unknown.

Offline backup takes an exclusive lock. If another process holds it, the command exits 75 and leaves the source unchanged. Back up a served Store through its host with `--state DIR --group NAME[@INCARNATION]`. The CLI seals the capture into `TARGET` under the custody's checkpoint key. A
restore publishes a child with a fresh StoreId, even at `latest`, and records its parent and
boundary as provenance; the parent's handles and Positions are foreign to it ([STORE-SPEC §15.3](../../core/programs/store/STORE-SPEC.md#153-backup-api-and-writable-restore)).
An interrupted restore leaves a directory that no `open` accepts; remove it and run the restore
again. The `--release` forms exit as the release does when it refuses to start (nonzero,
`store verify found N problems` on stderr).

A successful rehearsal against rows prints `plan DIGEST`. To authorize that same
plan on a stopped Store, start the candidate with `--hirsel-install`<!-- doc-ref: external --> and `--plan DIGEST`.
The Store compares the candidate image and the recovered catalog version before
rotation or claim. The report lists any validation scan and the largest fan-in
observed for each lookup handle. `--snapshot` checks the catalog without reading rows.

`store rehearse` refuses a Store format or Describe layout mismatch before planning and reports the stored and supported numbers.

`store rehearse` prints one line for each step of the plan: `resolve T: value schema N
appended, R rows keep their stored schemas`, `add table T`, `backfill T.IX (CAUSE): read
N, wrote M` (`backfill T (evolve)` or `(compact)` for a table rewritten as a new incarnation, `backfill T (seed NAME)` for a table the seed NAME built), `drop table T: R rows deleted` and `rename table T to U`. Each refusal is
`refuse CODE COLLECTION PATH: CAUSE (stored schema N, R rows, stored T, declared U);
remedy: REMEDY`. The codes are SE101 (a stored field is not declared), SE102 (a declared
field is not stored and has no default), SE103 (a stored variant is not declared), SE104
(a variant moved), SE105 (a type changed), SE106 (the key changed), SE107 (a stored field is an earlier
name of a field that is also stored), SE108 (only one variant payload has field names),
SE201 (a stored collection is not declared), SE202 (a collection changed kind), SE203 (a collection
stated as former or renamed away is also declared), SE204 (the old and the new name of a
renamed collection are both stored), SE205 (a collection is declared above the
`store.renamed` line that names it), SE206 (a table is declared above the `store.evolve` or
`store.compact` line that names it), SE207 (two hops of a table read its stored shape), SE208
(a hop's output is neither the declared type nor another hop's input), SE209 (a `store.evolve`
or `store.compact` line names a table that is not declared), SE210 (a table is declared above the
`store.former_table` or `store.seed_target` line that names it), SE211 (the store holds some of a
seed's targets and not the others), SE212 (no seed owns a `store.seed_target`), SE213 (a hop
or seed lists a collection its reads cannot name, with the rule), SE301 (two rows give one Unique
key), SE303 (two source rows of a seed emit one target key with different values) and SE304 (a
source row makes more reads than its statement allows, with the row's key). A `drop
table` or `rename table` line comes only from a `store.former` or `store.renamed` line in
`schema` that found its collection in this store; one that finds nothing prints nothing. An
`incarnation NAME: table id OLD becomes NEW, a provenance break: …` line comes from a
`store.evolve`, `store.compact` or seed that rewrites a stored table under a new id: handles,
pins, forks and restores from before it read the old rows only under the old id. The last line is the rollback verdict: `rollback: the previous release
opens this store after activation`, the same with `only if it declares a default for
each of: …`, or `rollback: the previous release is refused this store after activation:
…`. A plan with a refusal exits 1, and stderr carries `migration refused: ` and the first
refusal. `--json` puts the report in `result.report` of one [envelope](cli.md#machine-output),
also when the plan has a refusal.

| Exit status | Meaning |
|---|---|
| 0 | Done |
| 1 | Refused with a reason on stderr, or `verify DIR` found a scrub fault |
| 2 | Usage |
| 75 | A writer holds the store |
| 104 | `store rehearse` or a `--release` form refused the named executable because it is not a place |

## Coverage

*[Coverage](../coverage.md) is the full text.* A coverage build also records the functions and
source control-flow arms that a run reaches. It is the same build
([CAP-9](capabilities.md#cap-9-recording-is-outside-the-program)), and no program reads the
records (R28).

| Form | Does |
|---|---|
| `hirsel test --all [package-dir] --coverage [--json]` | builds the coverage build, runs the selected tests and reports the functions and arms they reached; with `--laws`, also each test's law rows |
| `--coverage-out FILE` | also writes the merged profile |
| `--coverage-base FILE` | adds a diff against an earlier profile |
| `--coverage-targets FILE` | restricts the list of unreached sites to the source ranges in FILE |
| `--coverage-runs` | keeps one row per run in the profile |
| `hirsel coverage merge INPUT... [--base FILE] [--targets FILE] [--json] [-o FILE]` | merges profile files, directories and `@LIST` files (one path per line) and reports the result without running tests |
| `hirsel coverage diff BASE NEW [--json]` | lists the sites reached in one profile and not the other |
| `hirsel coverage diff PROFILE --test DEFINITION [--json]` | lists the sites only the profile's other tests reached, and only that test reached |

Each coverage option implies `--coverage`. A narrowed run is allowed. Coverage never changes an
exit code: `hirsel test` exits as it does without it, and `hirsel coverage` exits 0 when it
reports, 1 when it refuses an input (another format version, or inputs from builds of
different sources) and 2 on usage errors.

Coverage never enters a law row.

## Test rounds and explanation

| Form | Runs |
|---|---|
| `hirsel test --all PKG` | One round with no seed. |
| `hirsel test --all PKG --doc` | Run the fenced Hirsel examples in the package's module documentation. |
| `--sim` | One round with seed zero. |
| `--seed S` | One round with seed S. |
| `--sim --seeds N [--seed-base K]` | N rounds beginning at K, or zero if omitted. A zero round count or a range past the last u64 is refused. |

`--doc` runs each `hirsel` fence in a leading `//!` comment as statements in
a test function. Reaching the end of the example passes the test. Refer to the
documented package's public API as `package.member` for the root module and
`package.module.member` for other modules. Failures identify the original
source file and line.
An empty set of module examples passes. Publication runs these examples before signing.

Listing, explaining and running tests in a package or workspace take one scope.
`--all`, the default, keeps the tests selected by the other flags.
`--affected --since BASE` intersects those tests with the impact of a change.
Repeating a scope, combining scopes or supplying an empty base
exits 2 before any package or cache access. Help, settings and linking an
explicit entry with `--entry DEF -o FILE` do not select tests.

```sh
hirsel test --workspace --all
hirsel test --workspace --affected --since previous --explain --json
hirsel test --all --exact local/app@1/tests/test_twice
```

The native client accepts a package or workspace directory relative
to the working directory, or the digest of a saved snapshot. Supply a
matching package directory for a package comparison. With `--test-cache DIR`,
`--explain` saves the selection snapshot under its head digest unless
`--no-cache-write` is set. An explanation executes no bodies and publishes no
pass. `--all --explain --since BASE` compares without pruning. A revision
comparison conflicts with `--watch`.

The plan records requested and selected definitions, the base and head,
completeness, decisions with resolved package paths, removed definitions
and affected packages without checked tests. Production changes follow
bindings in both revisions. A package's own test sources and test-only
dependencies affect its suite. A changed launch identity or an uncertain
dependency keeps the corresponding candidates. A missing affected baseline
expands to the requested set and marks the comparison incomplete. Invalid
workspaces and stale locks fail. A valid empty intersection reports zero
affected tests and creates no pass. A cache hit remains distinct from an
impact exclusion. `--rerun` forces the retained tests to execute.

A seeded determined run also derives a closed single-unit dispatch schedule
from its seed. The schedule stream is independent of the world seed supplied
to the program. Runs that use host readiness or request live interleavings
keep their configured dispatcher.

`--test-cache DIR` selects the trusted host pass store, a `0700` directory of one
user on one host whose passes are `Local` (T0) and never shared across trust
tiers. A directory with a wider mode or another owner is left as it is: the command warns
on stderr and runs the tests without it. DIR lies under the working directory or the user
cache root. By default it is `test-passes` under the user cache root.
`--no-cache-write` reads recorded and received passes but writes none: no pass
record, no dispute and no upload, as an untrusted runner should.
`--rerun` executes the selected tests. `--test-timeout` bounds each test's
execution, excluding build time, on both native engines and `eval`.
[Time limits](cli.md#time-limits) bound the compile and the whole command.
The only setting a local test takes with `--set` is
[`tests.root_limit`](../launch-settings.md#tests-root-limit). The
`host.registry.check.*` settings bound a program's `Compiler` grant. A test's
compiler workers take the default limits, so `hirsel test` refuses them.

The terminal report ends with one summary of the test run rows. Each row counts
once as passed, failed, timed out, incomplete, cached or not run. A stopped run counts as failed,
and a reused pass counts as cached. The summary then repeats the repro line of each
unsuccessful run ([test failures](#test-failures)). `--json` includes the same counts
under `summary`, with keys `passed`, `failed`, `timed_out`, `cached`, `not_run`, and
`incomplete` (omitted when zero).

### Test selection and scheduling

The native client discovers tests from parsed declarations in the verified
package inputs. Listing needs no body checking, lowering or linking. For
execution, the compiler keeps selected `@test` functions and the tests they
reference transitively. Only the selected entries get run rows. Non-test
declarations and dependency checks still apply. Use `hirsel check` to check
every test body, including those outside the selection.

A selector that matches no test is refused before any body is checked. So are
selected tests that need a grant which neither a `--grant` option nor the manifest
gives them ([tests](hdata.md#tests)). The command then exits
1 and prints one `missing --grant KIND` line for each missing grant, with the first
three tests that need it and a count of the others. A `Secret` or `Cred` line gives
the parameter's name and never its source. A seeded run compares its grants later,
because it first refuses the parameters it cannot simulate.

- **`--list`** prints the selected test instances. It honors every selection, seed
  and round option, runs no test or refusal case, and reads and writes no pass.
  The terminal prints one `DEFINITION` or `DEFINITION (seed S)` line per instance.
  For one package, `--json` prints a document with `mode: "list"` and a `tests`
  array. Each instance has a `definition` and a `seed`. The seed is null for an
  unseeded instance.
- **`--failed`** selects the recorded failed, timed out or stopped instances of the
  checked tests allowed by `--filter`, `--exact` and `--group`. It keeps the history's order and
  selects each `(definition, optional seed)` once; an unseeded instance is not seed zero.
  A test that no longer exists is ignored. History lives in `--test-cache`, keyed by the
  canonical package directory. Executing any instance of a test replaces that test's
  entire failure set, leaving other definitions alone. `--list` and `--explain` never
  change failure history and show an empty selection if nothing matches it. Execution
  with no selected instances exits 2 unless the run includes refusal cases.
  `--failed` conflicts with `--sim`, `--seed`, `--seeds` and `--seed-base`. Remote tests
  select from client history, including an explicitly empty history, never the worker's.
- **`-j N`** runs up to N test instances at once. Without `-j` the width is the CPU
  count of the process affinity mask, lowered to `HIRSEL_JOBS` ([cli](cli.md)) and to
  `HIRSEL_MAX_JOBS` when that is a positive decimal; an unset, empty, zero or
  non-decimal `HIRSEL_MAX_JOBS` is ignored. A run on the worker pool without `-j` has
  width 2 whatever these say. An explicit `-j` always wins. Each instance reaches, looks
  up, builds and runs its test on its own worker. Test builds share the compiler process's
  memory grant. Each admitted build uses one thread and releases its seat before
  launching the test. A test instance is admitted concurrently only while the sum
  of running instances' memory budgets fits the process memory cap; when none are
  running, the next instance is always admitted so a single test at or above the
  cap never deadlocks. A test granted a writable directory other than `Dir(".")`, in
  the manifest or on the command line, starts once the others have ended and runs alone. Rows, repro lines and the summary
  are the same at every N and print in selection order. A refusal sweep uses the
  jobs for ordinals of one test instance at a time.
- **`--entry DEFINITION -o PATH`** builds the entry DEFINITION, as `build --entry`
  does, from the package with its test sources and test dependencies, writes the
  executable to PATH, and runs nothing. It checks all of the package's other code
  but no test body. The executable holds only the command line's
  `--grant` and `--dir` authority and its `--set build.root_limit`; the manifest's
  `tests` grants, dirs, limits and runs do not apply. It takes a single `--entry`;
  `--entry` without `-o` selects tests as `--exact` does.
- **`--fail-fast`** starts no test after the first unsuccessful run. Tests already
  running finish. Each test left unstarted prints `not run DEFINITION: --fail-fast after
  an earlier failure` and, under `--json`, is a row `{"definition", "engine",
  "passed": false, "not_run": true[, "seed"]}`. It cannot be combined with `--explain`.

### Test engines

Native tests run the same code in both profiles and keep every frame pointer. `--release`
selects a separate cache identity.

Use `--laws` to observe settled law outcomes without a tape. Use
`--replay` to record and replay a qualified scoped test, or
`--replay --tape FILE` to replay it without live grants.
See [recording builds](../recording.md#recording-builds) for admission and verdicts.

### Test groups

`TestRun.group` in the [manifest](hdata.md) puts a test in a group, for example the tests that need an
installed toolchain. The name is one word.

- A test with a group is left out of every run, under `--all`, `--affected`, `--workspace` and
  `--filter`, unless `--exact` names the test or `--group` names its group.
- `--group NAME` selects only the tests of that group. Repeat it to add groups. `--filter` and
  `--exact` narrow the result, and an `--exact` test outside the named groups is refused.
- A group that no selected package has is refused with status 2. In a workspace, one member is
  enough.
- A left-out test is still type-checked. It is left out before grants, limits and launches are
  worked out, so it asks for none of them. A test that runs needs its grants as always.
- The report names each left-out test under its group. With `--json`, `result` has
  `"left_out": [{"group": NAME, "tests": [DEFINITION, …]}]`, and has no such member when
  nothing was left out. `--list` and `--explain` report the same. An affected run
  names only affected tests.
- A left-out test neither passes nor fails. An `--all` run that leaves out every selected test exits 2.

### Test failures

Every unsuccessful run carries the same two facts on both outputs:

- **Repro line.** One POSIX shell command, `hirsel test --all DIR --exact DEFINITION [--seed S]
  SETTINGS…`, that run from the same directory selects only that test
  at that seed and reproduces its run. DIR is the package operand as typed, or the member
  that `--member` names (`.` when neither is given). SETTINGS are the options of the original
  command as typed, in order, that choose what is built, what the run observes or where it
  runs, `--laws`, `--local`, `--package-store` and `--group` among them. Left out are the other
  selection options (`--filter`, `--exact`, `--entry`, `--failed`, `--list`, `--refusals`),
  rounds (`--seed`, `--seeds`, `--seed-base`), scheduling (`-j`, `--fail-fast`),
  compile limits (`--timeout`, `--compile-timeout`), use of the lock, network and test cache
  (`--locked`, `--frozen`, `--offline`, `--test-cache`, `--no-cache-write`), and options that
  only write a report or a file (`--json`, `--test-outputs`, `--report-phases`,
  `--self-profile`, `--generate-trace`, `--metrics`, `--record`). A word with a shell
  metacharacter is single-quoted. The terminal prints it as `  repro: LINE` under the
  failure row. The terminal summary prints one repro for each failure group.
- **`failure`.** Under `--json` the row has `failure: {kind, site, detail}` and
  `repro`. `kind` is the [FAIL-2](failure.md) primary cause (`Overflow`, `Bounds`,
  `Division`, `Unwrap`, `Fail`, `Cancelled`, `Capacity`, `OutOfTime`, `Stack`) with its
  `site` and `detail` (the `fail` text, the unwrap detail or the capacity request), and
  `causes` lists any further causes in the same shape. Otherwise `kind` is `error`
  (the program's `error: TEXT`, TEXT in `detail`), `exit` (another status, `status N`),
  `run_stop` (the stop's name), `not_started` (the reason), `signal` (the signal
  number and its name when known, such as `signal: 11 (SIGSEGV)`, in `detail`;
  the numeric `signal` is also a field of `failure`),
  `timed_out`, `incomplete` (an inconclusive simulated run such as `SimOutsideWait`, exit `102`,
  diagnostic code `unproved`, recording no pass), `stopped` (the runner stopped the run; `site` names a recording refusal
  site), `unobserved` (the run ended successfully but the law rows `--laws` asked for, or a
  seeded run's own output, could not be observed; the cause in `detail`), `sim_capture` (a
  simulated run whose record is missing, malformed or contradicts its exit or, without `--laws`,
  whose output was clipped or malformed) or `failure` (a failure with no cause line; its last
  stderr line). `site` and
  `detail` are null when absent.
- **Nondeterminism.** An executed determined run whose status, stdout, stderr or
  requested observations contradict the recorded pass under its key
  ([PROG-4](programs.md#prog-4-tests)) fails with `kind` `nondeterministic`, whether or
  not the run itself passed. The runner never retries it: in Hirsel a determined run
  that changes is a runtime or runner fault, not a property of the test. `detail` is
  `differs from the recorded pass in PARTS`, PARTS the differing ones of `status`,
  `stdout` and `stderr`, or `observations` when only those differ. The failure adds
  `recorded: {status, stdout, stderr}` and `run: {status, stdout, stderr[, failure]}`,
  `failure` being the run's own failure in the shape above. For a received pass,
  `recorded.tester` gives the original signer’s key ID and `detail` includes it. The terminal row prints
  `nondeterministic, DETAIL` and both runs' outputs. A contradiction of this host's
  own pass (`disputes/<key>` in the pass store) makes the key ineligible for reuse
  until `hirsel cache gc` expires it, so a later run of it reports its own result. A contradiction of a received pass
  (`disputes/remote/<tester id>/<key>`) quarantines only that tester's pass of the
  key: this host's passes and other testers' still serve. A timed-out run is
  reported as `timed_out`, since a deadline is no evidence that the result changed.

A test's stderr never enters the JSON report outside a `nondeterministic` failure; the
terminal row still shows it. For a run that ends with `signal` or `exit`,
`--test-outputs DIR` also names the saved stderr file on the terminal and in the
JSON row's `stderr_path` (including when that run contradicts a recorded pass).

The terminal summary groups failures of the same test and engine by the kind
and full site of the first cause with a site. When the cause chain has no site,
the runner groups by the primary failure kind and detail. Groups print in
order of first occurrence with their run count and a repro for the lowest
seed in the group. The runner reports per-run rows, output files and kept
tapes individually.

### Admission sweeps

`hirsel test --all --fail-each admission` uses the diagnostic runtime to count the
test's positive byte admissions that fit ([MEM-21](budgets.md#mem-21-admission)). After the
baseline passes, the runner starts one fresh process per admission
and refuses that admission once with `Capacity`. Each process uses the same
test seed, starts in a fresh private working directory and writes a private
report. Launch charges
before the test runs and charges from an already admitted byte bound or
finalizer grant are outside the sweep. The admission of the bound or grant
itself can be refused.

A rerun may pass or let the injected `Capacity` escape as its only failure.
A different outcome, a changed admission prefix before the refusal, or retained
charges or host handles fails the sweep at that ordinal. The report names the
lowest failing ordinal, adds it as `failure.admission` under `--json`, and prints
the command to reproduce the sweep for that test, seed and engine. Sweep runs
do not read or write ordinary cached passes.

Sweeps require a diagnostic runtime and run without tape capture.

Both refusal sweeps assign ordinals in increasing order and run up to `-j`
at once within one test instance. When set, `HIRSEL_JOBS` caps that width.
Without `-j` the width is the available CPU count capped by `HIRSEL_JOBS`.
Instances requiring exclusive host access and emulated instances sweep
serially. When the runner observes a failed ordinal, it assigns no further
ordinals. In-flight runs finish so the runner can report the lowest failure
with its own output.

### I/O sweeps

`hirsel test --all --fail-each io` runs each selected test once to record the guest
I/O operations it issues, in order, and then runs it in a fresh process for
each recorded operation. Each pass uses the same seed, a fresh private
working directory and its own report. The operation at the selected one-based
ordinal returns
its typed I/O failure with zero bytes committed. For file and stream I/O
this is `Other(EIO)`. Cancellation and authority refusals take precedence.
The ordinal counts the original guest operation once, including when it
parks before issue. Resumption, internal retries, delivery, resource
closure, other cleanup and launcher I/O are outside the sweep. Infallible capability reads and waits
are outside the sweep.

A test must pass with the injected error for each ordinal. A different
operation or source site in the prefix through that ordinal fails the
sweep. The report names the lowest failing ordinal and its repro command.
Under `--json` the ordinal is `failure.io`. The runner bypasses the
ordinary test pass cache and uses the diagnostic runtime without tape capture.

### Reactor reuse

`hirsel test --all --require-reactor-reuse epoll` runs each selected test, one at
a time, on the epoll readiness backend. Each run gets a fresh private
working directory, removed after the test exits, where the test writes its
reactor report. The test passes only if it passes and its report is exactly
56 bytes: seven little-endian `u64` words, `backend` (2 for epoll), `slot`,
`previous_generation`, `generation`, `reused`, `submitted` and `delivered`,
with `reused > 0`, `0 < previous_generation < generation` and
`0 < delivered <= submitted`. A missing or malformed report fails a passing
test. A failing test keeps its own failure. A passing run reports the seven
counters as `reactor.*` witness counts. The option runs only locally on Linux,
and only for tests that take `Net`; a selection without one is refused.
It cannot be combined with `--fail-each` or simulation, keeps the test
timeout and bypasses the ordinary test pass cache.

### Native test loader paths

For a local native run, repeat `--library-path DIR` to set the test child's
`LD_LIBRARY_PATH` (`DYLD_LIBRARY_PATH` on Darwin) and `--vulkan-icd FILE` to set
`VK_DRIVER_FILES`. Each list is joined with colons in command-line order.
Relative paths start at the invoking directory. Each argument must be a single
nonempty path without NUL, `:`, `;` or a `..` component. The loader resolves
the files when it runs. These settings apply only to the native test process.
They do not change the compiler, helpers or the test's guest `Env` grant.

Either option bypasses reading and writing recorded passes, because libraries and
manifests can change in place. They require a local run and cannot be combined
with `--remote`, `--list`, `--explain`, `--link-only`, simulation, corpus replay,
recording, `--failed` or `--fail-each`.

### Test outputs

- **`--test-outputs DIR`** writes the standard output and standard error of every
  reported run, executed or replayed from a recorded pass, to
  `DIR/DEFINITION.stdout` and `DIR/DEFINITION.stderr`, or `DIR/DEFINITION.S.stdout`
  and `.stderr` for seed S, creating the directories the definition path names and
  replacing an existing file. Workspace members share `DIR`. Each definition
  path includes its package identity. A run the runner stopped, a not-run instance and a
  refusal case write nothing. A failed write fails the request after its report. This
  is the machine channel for exact binary output, including NUL and non-UTF-8
  bytes. Report text can abbreviate long streams. With `--test-outputs`, a run
  exceeding 64 MiB of combined captured stdout and stderr (including any
  observation records) fails with `output_limit` and writes neither file.
  A deterministic test taking only `Stdout` or `Stderr` can replay its saved
  bytes. An abbreviated report is never used to reconstruct a stream.
  `--test-outputs` cannot be combined with `--link-only`.

### Law report file

`HIRSEL_LAW_REPORT=PATH` gives `hirsel test` a phase-timing sink. Leave it unset
to read the JSON envelope on stdout as usual.

- **Sink.** Create a fresh, private, writable file for each invocation before
  setting the variable. The compiler opens it for append and never creates it; a
  missing or unwritable file fails the request on stderr before any test runs.
  Do not share one file between concurrent invocations.
- **Records.** The compiler and its test workers append newline-terminated JSON
  records, one write each. A phase record has `phase`, `start_ns`, `end_ns` and
  `pid`, plus `store` timing when the phase touched the store. Clock values are
  monotonic nanoseconds and only comparable within one invocation. A test build
  reports `inputs` (reading sources and identifying cached work), `parse`,
  `compile_check`, `case_check` (preparing refusal cases), `lower`, `codegen` and
  `link`. A phase that did not run has no record.
- **Cache lookups.** A lookup record has `lookup`, `outcome` and `pid`. `lookup` is
  `test_binary`, the linked tests, `member_check`, the check of the package's own
  bodies, or `selected_check`, the smaller check of only what the selected tests reach,
  which replaces the full check after a `member_check` hit. `outcome` is `hit` or
  `miss`. A `test_binary` miss also has `reason`: the first input that changed since
  this selection was last built (`compiler`, `target`, `grants`, `options` or
  `sources`), `first_run` when it never was, `evicted` when nothing changed but the
  binary is gone, `pass_keys` when a binary is kept but this run must build once to
  record passes, `uncacheable` when the build may not be reused, or `unavailable` when
  the cache cannot be opened. A `selected_check` miss has the reason `refused`: the
  smaller check was refused, so the full check ran. Records name kinds of input only,
  never a path, value or source text.
- **Envelope.** With `--json`, the `test` result envelope (an executed run or
  `--list`) is appended to the file in place of stdout. It is the one record with
  `v: 2` and `command: "test"`. For one local package, its `result.mode` is
  `"list"` for `--list`, and otherwise `result` holds `tests` and `summary`.
  Workspace, remote and `--link-only` reports use the same sink with their own
  `result` shapes. A phase still open when the report is written, such as
  `test_planning` and `request_setup` around a `--list` report, ends after it, so
  completed records of phases that began before the envelope may follow it.
  Without `--json` the terminal report goes to stdout and the file holds phase
  records only.
- **Other failures.** The variable does not reroute every diagnostic. A request
  that fails before the test report, such as an argument refusal or a check or
  setup failure, reports on stdout and stderr through the ordinary
  [machine output](cli.md#machine-output) path, and the file may hold only phase records.
- **Reading.** Read the file after the process exits. Select the single `test`
  envelope by `command` and mode, and accept only those completed phase records after it.
  Check the process exit status as well as the file: treat a missing envelope, a
  second envelope, an unterminated last line or a malformed record as incomplete
  evidence. If a phase append fails, the compiler warns on stderr and the request
  fails instead of writing the envelope.

### Test debugging

`hirsel test` keeps no tape of a failed test. Use the [repro line](#test-failures) to repeat a
failure. A scoped test can be [recorded and replayed](../recording.md) with `--record` or `--replay`.

The package's [refusal cases](programs.md#refusal-cases) run before its tests.
A run without `--filter`, `--exact` or `--group` checks every case, in every round. With
any selector the cases are skipped; `--refusals` checks them as well.
`--explain` and `--link-only` run no case. The terminal prints `pass checked refusal PATH` or
`fail checked refusal PATH` for each case, followed by one indented line per
failure, and the summary names each failed case as `refusal case PATH`. A case
counts once as passed or failed. Under `--json` each case is a row of `tests`
with keys `definition` (the case's path as `tests.refusals` lists it),
`refusal: true`, `passed`, `source: "checked"` and `failures`, a list of
strings. `hirsel test` exits 0 when every selected test and every case passes,
1 when any fails, and 2 when the run has neither a selected test nor a
refusal case.

A local `hirsel test --all --fixture NAME=DIR` makes an existing directory available
to a test's `Dir` parameter named `NAME`, with read-only authority. The test's other
`Dir` parameters, and those of other tests, take the manifest's directory grants in
order. Tests that need separate
launches each receive the fixture they name. A manifest's
`ReadOnlyDir("NAME")` or `InstalledDir("NAME")` can also refer to the binding, and then
fills no other parameter. A relative `DIR` resolves from the invoking directory. A workspace test passes explicit `--grant Exec=…`
and `--grant Foreign=…` options to each selected member. A `Foreign[I]` parameter
needs a test binding for its exact interface. A manifest's `Foreign("DEFINITION")`
grant supplies that binding. An external native interface also requires explicit host
approval. Pass `--grant Foreign=DEFINITION` to supply approval and, when needed,
the test binding. A Wasm interface can use its manifest binding on its own
under [FFI-14](foreign.md#ffi-14-determinism-traps-and-replay).

### Run-directive suites

Each file a manifest lists in [`tests.run_suites`](hdata.md#tests) is read for its anchored
`// expect: run` lines, each one required case named `FILE:LINE FUNCTION(ARGS)`. The
directives are never executed from comments of other files. In every round a case reports
the row of the selected package's `@test` that covers it, under the case's name: a test
whose body is only `assert(FUNCTION(ARGS))` or `assert(FUNCTION(ARGS) == VALUE)` and
`Ok(())`, however it is laid out, which observes the case's value, runs on an engine the case
needs and holds exactly its Net grants. A case that also checks a trace, retained bytes,
copies, controls or an environment, or expects a failure, has no covering test. A case
without one fails with cause `run_case` and the reason. An unreadable suite, or one without
a run line, fails as one row named by its file. Under `--json` each round ends with a row
`run-case coverage` that passes only when every case has exactly one freshly passed row; a
cached, skipped or failed case keeps it failed. Such a run executes the covering tests again
and may reuse the passes of the others. No selector names a case or this row, so the command
a failed one prints runs the whole suite.

## Registry publication and routing

Phase 1 routes each scoped package by longest whole-component prefix in the invoking user's
`hirsel/config.hdata`. A route pins its HTTPS origin, both log keys and a trust policy.
The toolchain ships a built-in `Global` route to `https://pkg.hirsel.ai` with the public log and
legal keys and the deployed quorum; today that is `Preview`, the single-operator signed-log
wipeable preview (quorum 0). A user `Global` row replaces it, and longer user prefixes win over
it. A `Witnessed` route requires two independent witness pins.
`hirsel build --emit recipe --code-store DIR` keeps its executable recipe meaning. When publishing
a source tree, the host passes [`--workspace-root DIR`](cli.md#workspace-commands) to `build`,
`check` and `test`. DIR is the root of the submitted tree, even when the package is a member
below that root. None of the three commands looks for a workspace above the tree.
Scopes, grants, proofs and the wire are specified in [the registry protocol](registry.md).

### Commands

| Command | Does | Signer's role |
|---|---|---|
| `hirsel publish [DIR\|FILE.hpkg] [-o LOGGED.hpkg] [--workspace] [--source-commit HEX] [--ci]` | Checks, packs, routes, signs and uploads library releases or a signed App archive (`-o LOGGED.hpkg` writes the archive with log inclusion evidence; `--source-commit HEX` records a 40- or 64-hex Git commit ID; `--ci` signs as the running GitHub Actions job, below) under enrolled scopes, then verifies inclusion and prints the receipt. Every non-toolchain dependency in the checked closure needs a matching release at the receiving registry; local Git pins stay exact ([Packages](packages.md#6-publishing-a-library)) | Owner or publisher |
| `hirsel registry keygen PATH [--json]` | Creates an ML-DSA-65 seed-only PKCS#8 PEM file at PATH with mode 0600, creating missing parent directories and refusing an existing file. Prints the path, algorithm, fingerprint and public subject. The JSON object also includes the base64 public key in `public_key`. | None |
| `hirsel registry enroll (SCOPE \| --self-certified)` | Enrolls a scope without a release (below) | Member of the new grant set |
| `hirsel registry whoami` | Lists the signers the client can use and, for each, the scopes where it holds a grant and its role, each checked against the scope's newest bind or rebind entry. With `--registry` it asks only the registries those pins name | None |
| `hirsel registry scope SCOPE` | Prints the scope's proof channel and evidence, its grants, its generation history, its packages and the route's preview or witness state | None |
| `hirsel registry grant SCOPE (KEY \| --agent FINGERPRINT \| --ci WORKFLOW [--environment NAME]) --role ROLE [--labels a,b] [--advise]` | Adds one grant, or replaces the grant its subject holds, by a rebind | Owner |
| `hirsel registry revoke SCOPE (FINGERPRINT \| WORKFLOW)` | Removes one grant by a rebind | Owner |
| `hirsel registry ci init` | Writes the forge's CI file and grants its workflow a publisher role | Owner |
| `hirsel registry retire NAME@VERSION --reason REASON` | Logs a retirement; REASON is `security`, `deprecated`, `invalid`, `renamed` or `other` | Owner |
| `hirsel registry reinstate NAME@VERSION` | Logs a reinstatement | Owner |
| `hirsel registry advise NAME@VERSION (--osv FILE \| --withdraw OSV-ID)` | Logs an advisory with its OSV sidecar, or its withdrawal | Owner, or publisher with `advise` |
| `hirsel registry recover SCOPE --code-file PATH` | Signs with the recovery owner to grant a new owner key (below) | Owner (recovery) |
| `hirsel registry watch SCOPE... [--expect FINGERPRINT]... [--retire-unexpected]` | Replays both logs and reports every release, rebind and status event since its last run (below) | Owner, for `--retire-unexpected` |
| `hirsel registry takedown NAME@VERSION --reason TEXT` | Logs a legal removal, signed with the registry's legal key | Legal key |

`retire`, `reinstate` and `takedown` take an optional `-m TEXT` message. Each status command
finds the root and its previous event itself from the verified logs. `--withdraw` resends the
current OSV record for that ID with `withdrawn` and `modified` set. A mutating command derives
the scope's current generation from the verified release log; it never takes one as input.

`publish` and every `registry` command except `keygen` accept
`--registry SCOPE,ORIGIN,LOG,STATUS,LEGAL_HEX`, which pins one route for that command, and
`--roots PEM_FILE`, which trusts a CA bundle for registries on `127.0.0.1` only.
`takedown` signs only with the key file that `--key` or `HIRSEL_SIGNING_KEY` names; no
grant can stand in for it. Repeating a removal returns its first event.

`grant` gives the subject named by KEY, a file holding one OpenSSH public key line
(`ssh-ed25519` or `sk-ssh-ed25519@openssh.com`) or one canonical subject wire array; by
`--agent`, the ssh-agent key with that fingerprint; or by
`--ci`, the `oidc` subject for WORKFLOW in the repository of the
current directory's `origin` remote, whose numeric ID the client reads from the forge's
public API. `--environment NAME` sets that subject's environment,
which is otherwise null and which a GitHub subject requires. ROLE is `owner` or `publisher`. A publisher grant takes
`--labels a,b`, a list of package labels that is otherwise null,
and `--advise`, which adds `advise` to its actions. `revoke` names
the grant by fingerprint or by workflow path; a workflow path that matches more than one
grant is a usage error.

`hirsel registry ci init [--forge KIND] [--environment NAME] [--labels a,b]`
detects the forge from the `origin` remote when `--forge` is omitted or `auto`. Select another profile with
`github`, `gitlab`, `forgejo` or `sourcehut`. It reads the repository's numeric ID from the
forge's public API where the forge exposes one, writes a job that runs `hirsel publish --json`
in environment NAME (default `release`), and grants that workflow a publisher role.
The GitHub job is `.github/workflows/hirsel-publish.yml` with `id-token: write`, and runs
`hirsel publish --ci --source-commit "$GITHUB_SHA" --json`. It accepts
only `push` or `workflow_dispatch` on `refs/heads/main`. The deployment environment must independently
restrict deployments to that branch. Other profiles trigger on tag pushes.
The Forgejo job is `.forgejo/workflows/hirsel-publish.yml`. The SourceHut job is `.build.yml`. The
GitLab job has `timeout: 15m`; it is written as `.gitlab-ci.yml` when that file is absent, and otherwise
the command refuses with `usage` and carries the job text in the refusal. For a forge without
an OIDC issuer, the command makes a new Ed25519 key, grants it a publisher role, writes its
private key to a mode 0600 file, and reports the path for the CI secret read through
`HIRSEL_SIGNING_KEY`. The file is `$XDG_DATA_HOME/hirsel/ci/ID.p8`, where ID is the SHA-256
of `HOST/PATH` in lowercase hex, and a later run uses the same key. The grant comes first, so
a job never exists without one. The job installs the release of the `hirsel` that wrote it;
a development build refuses with `usage`. A different job file already in place is a `usage`
refusal that carries the job text.

This client cannot yet read a GitHub or GitLab repository ID or sign as a GitLab workflow.
For those forges `ci init`, `grant --ci` and `enroll --ci` exit 3 with
`registry_authority` and change nothing. It also cannot reach an ssh-agent:
`--agent-key` exits 3 with `registry_role` and `grant --agent` with `registry_authority`, so
use a key file. `grant` accepts the workflow's `oidc` subject array
from a file. A GitHub subject must name an environment: a grant set with a null one exits 3
with `registry_environment_required` before anything is submitted.

With one registry scope, `hirsel registry ci init --dry-run --forge github --json`
returns a v2 `plan` with outcome `Planned` and effect `none`. Its result contains
`forge`, `scope`, `role`, `labels` (comma-separated text or null) and `requirements`.
The requirements give the issuer, workflow, environment, event names, ref, source commit
placeholder `$GITHUB_SHA`, per-intent audience template and built-in Preview trust
(origin, quorum and pin digest). This offline plan neither discovers the repository
nor verifies deployment protection, user routes or grants.

`hirsel publish` and `hirsel registry publish` share the same options. For a library,
`--ci --source-commit HEX` signs as the running GitHub Actions job. The job runs
`hirsel publish --ci --source-commit "$GITHUB_SHA"` from `push` or `workflow_dispatch` on
`refs/heads/main`, has `permissions: id-token: write`, and names the GitHub environment
its grant names. `--ci` without a commit, or with `--key` or `--agent-key`, exits 2.

For each release the log does not hold yet, the client asks GitHub for one token whose
audience is that release's intent. It submits only when the token's issuer, audience,
event, ref and `sha` match and a grant names its repository ID, workflow and environment.
These checks only refuse early: the registry verifies the token and decides. Without a
usable token the command exits 3 with `registry_authority` and never tries a key. A job that
matches no grant is refused before the first submission, and `--dry-run` asks for no token.

The endpoint and its credential come from `ACTIONS_ID_TOKEN_REQUEST_URL` and
`ACTIONS_ID_TOKEN_REQUEST_TOKEN`. The endpoint must be an HTTPS host under
`.actions.githubusercontent.com` on port 443, and a redirect is refused. With `--roots` it
must be on `127.0.0.1` instead. Neither the credential nor a token is ever printed, written
to a file or given to another process.

`watch` keeps its last verified heads per scope under `$XDG_STATE_HOME/hirsel/watch`. An
event is unexpected when its signer is neither named by `--expect FINGERPRINT`
nor, without that flag, one of the signers the client can use. With `--retire-unexpected` and
an owner signer, it retires each unexpected release and reports the retirements. It runs once
and exits, so cron, CI or a resident agent can run it.

### Signers

The client discovers signers in this order and reports the one it chose:

1. Explicit: `--key PATH`, a Hirsel key-store PKCS#8 file or an OpenSSH private key file, or
   `--agent-key FINGERPRINT`, an ssh-agent key, or `publish --ci`, the running GitHub
   Actions job. An explicit signer is the only candidate.
2. Environment: `HIRSEL_OWNER_KEY` and `HIRSEL_SIGNING_KEY`, each a path or PEM text.
3. Local: the Hirsel key store `$XDG_DATA_HOME/hirsel/keys/`, then the ssh-agent's
   Ed25519-family keys, then `~/.ssh/id_ed25519`.

The key store holds Ed25519 keys as RFC 8410 PKCS#8 and ML-DSA-65 keys as RFC 9881 seed-only
PKCS#8, one file per scope named by the scope with `/` written as `_`. Each must be a regular
file owned by the user running the command, mode 0600. Without an explicit signer the client signs with the **least-privileged** candidate whose grant permits
the action: a publisher listing packages, then a publisher for every package, then a
publisher with `advise`, then an owner. Ties go to discovery order. A publish therefore signs
with a publisher key whenever one holds a grant, and owner keys sign only grant changes,
retirements and reinstatements. One fixed-audience token signs one intent; the client never
offers it for a second.

### Enrollment

`hirsel publish` never enrolls a scope or generates keys. Before discovering signers or
submitting any selected member, it verifies that each routed scope is bound at a fresh
checkpoint. If any scope is unclaimed, even with `--dry-run` or `--yes`, it refuses with
`registry_enrollment_refused`, effect `none`, and a `result.missing_scopes` list of
`{origin, scope, next}` entries. A failed checkpoint or trust check is not proof of absence.

```text
hirsel registry enroll (SCOPE | --self-certified) (--owner KEY | --generate-owner)...
    [--publisher KEY]... [--ci WORKFLOW [--environment ENV]] [--generate-recovery]
    [--key PATH | --agent-key FINGERPRINT] [--dry-run] [--yes] [--wait DURATION] [--json]
hirsel registry enroll --resume SCOPE
    [--key PATH | --agent-key FINGERPRINT] [--dry-run] [--yes] [--wait DURATION] [--json]
```

Enrollment logs a scope binding without a release. The initial grant set contains exactly
what you choose: `--owner KEY` adds a public key as owner, `--generate-owner` creates a
local ML-DSA-65 owner, and `--generate-recovery` creates an additional owner (see below).
`--publisher KEY` and `--ci WORKFLOW` grant publish-only access to all packages. Discovered
signers get no grants by default. The signer must already be in the chosen set; for forge
key-list proof it must also be an eligible listed key. Otherwise use the scope's line-based
proof channel. `--self-certified` takes no scope: it derives `k.hirsel.ai/FP` from the entire
canonical grant set and needs no outside proof.

Dry-run writes no keys or enrollment plan. With new keys it shows placeholders rather
than a proof line, intent digest, or derived scope name; with all public subjects supplied
it shows the actual digest. A live run validates the route, signer, proof channel and any
single-owner confirmation before writing keys. It saves the exact plan before submission.
If the proof line is not visible, exit 7 (`pending-proof`) reports the line, where to put it,
the grants, and a `--resume SCOPE` command. Resume uses the saved grant set and verified
route, without accepting grant or generation flags. After an uncertain reply it checks the
verified genesis for the exact intent rather than adopting a different binding. `--wait
DURATION` waits for the line before submitting.

**Recovery owner.** The client draws a 32-byte seed, derives the ML-DSA-65 key with
`secret.sign_key_from_seed`, and adds it as an owner. It writes the recovery code once to
`$XDG_DATA_HOME/hirsel/recovery/<scope>.txt` (the scope with `/` written as `_`), mode
0600, and never to stdout, stderr or the key store. The code is base32 of the seed (52
characters), `-`, and the first 4 base32 characters of H("hirsel.recovery-check.v1", seed),
where H is the length-framed SHA-256 of [Packages §1](packages.md#1-canonical-library-content).
The receipt names the file's path and the key's fingerprint only. While that file exists,
every receipt from a command on that scope, and `whoami`, carry the warning
`recovery-on-disk`. `hirsel registry recover SCOPE --code-file PATH [--revoke FINGERPRINT]...`
checks the code's check group, rebuilds the recovery signer, makes a new ML-DSA-65 owner key
in the key store, and signs a rebind that grants it and removes each `--revoke` grant. It
refuses with `usage` when the key store already holds a key for the scope.

### Agent contract

Every registry command follows these rules:

- **No command reads stdin or a terminal.** No command prompts or waits for a key. Output is
  the same with and without a terminal except for colour. Secrets come from files and the
  environment named above. **Run with stdin closed and no terminal, every command either
  completes or exits with a code from the table below.**
- **`--json`** writes one [v2 envelope](cli.md#machine-output) on every exit path,
  including usage errors. Read receipts under `result`, refusals under `error`,
  and diagnostics at the top level. Progress may go to stderr. No receipt or
  refusal carries secret material; it names file paths and fingerprints.
- **`--dry-run`** on a registry write command prints the plan, signs nothing and submits
  nothing. Newly generated enrollment keys and any values derived from them are shown as
  placeholders.
- `--yes` is required for exactly two hazards, and for nothing
  else: a rebind that removes or demotes the signing owner's own grant, and a grant set that
  would hold exactly one owner, including at genesis. Without it the command exits 4 with
  `needs_yes` and changes nothing. Authority
  consent for a dependency is `--allow` ([Adding a dependency](#adding-a-dependency)).

| Exit | Meaning | Example `error.code` |
|---|---|---|
| 0 | Done | No error |
| 1 | Internal error | `internal` |
| 2 | Usage error | `invalid_input` |
| 3 | The registry refused the request | `registry_role`, `registry_quota`, `registry_check_failed` |
| 4 | An explicit flag is required | `needs_yes` |
| 5 | Transient; read `error.retry.after_seconds` | `registry_busy`, `unavailable`, `registry_rate_limited`, `registry_forge_unavailable` |
| 6 | A checkpoint, proof, signature or witness quorum did not verify | `registry_trust` |
| 7 | Waiting on an outside proof | `registry_pending_proof` |

A publish receipt includes the package `name`, `version`, `root`, `release`,
`mode`, `scope`, `signer`, `card`, and Directory `url` under `result`. A workspace
receipt lists its members under `result.members`; on a partial publication this
records which members committed. Generations and leaf indices are decimal
strings, as on the wire. Registry warnings such as `registry_recovery_on_disk`
are items with `severity: "warning"` in top-level `diagnostics`.

The workspace form publishes dependencies first, stops at the first refusal, and reports
which members committed. A retry resumes by verifying those releases.

## Exporting library assets

`hirsel assets export [DIR] --from ALIAS --output OUT [--frozen] [--package-store DIR] [--libraries ROOT]`
writes the companion files of the selected member's direct dependency. Repeat
`--from` for several distinct aliases. It reads verified local package content or
the captured workspace member. It never fetches. `--frozen` requires a current lock.
Unbound, transitive-only, toolchain and asset-free aliases fail before publication.
OUT must be absent or an empty directory.

Files appear byte-for-byte at `OUT/<alias>/<path>`, preserving relative imports.
`OUT/assets.json` is an array sorted by alias and path. Each row names `alias`,
`package` (declared name), `version`, `root` (including `sha256:`), package-relative
`path`, integer `bytes`, lowercase hex `sha256` and `sri` (`sha256-` followed by
standard padded Base64 of the raw SHA-256 digest).
`audit` and `update` report the asset count, raw byte total and paths alongside
each affected dependency card. The JSON package or change row carries the note
in `assets`. The note leaves the authority verdict unchanged.

## Vendoring a workspace

`hirsel vendor [DIR] (--output STORE | --archive FILE) [--package-store CACHE]` exports the locked workspace's
effective published roots from the warm package store. `DIR` defaults to the current directory.
`STORE` names an absent or empty directory relative to the workspace root. For example, run
`hirsel vendor --output vendor` from that root and commit `vendor/`. In a fresh checkout,
run `hirsel check --frozen --package-store vendor` from the same location, naming a member
directory for a workspace with a virtual root. The snapshot preserves the build inputs.
It does not establish current registry status. [Package store](packages.md#7-package-archives-fetching-and-the-store)

`--archive FILE` writes the same closure, with the lock, as one file for a CI cache.
`hirsel vendor info [DIR] --json` returns `result.key`, or a `result.skip` reason when the
workspace or its lock is absent. `hirsel vendor import [DIR] --archive FILE --package-store STORE` verifies the whole
file against `hirsel.lock` and installs it at an absent or empty `STORE`; it exits 66 for a
missing file, 65 for an archive it refuses and 2 for other errors, and a refusal leaves
`STORE` unchanged. Give each job its own `STORE`, and save under the key the export printed.

## Finding libraries

`hirsel search QUERY [--local|--offline|--registry] [--symbol|--code] [--pure] [--authority KIND] [--allow KIND,...] [--scope PREFIX] [--limit N] [--registry-origin URL] [--roots PEM_FILE] [--json]`
searches the signed toolchain catalog and cached direct dependencies in `hirsel.lock`, then
makes one request to the package directory at `https://pkg.hirsel.ai`. The output puts local
modules first and includes public exports, authority, and the command to install a registry
package. A locally matched identity takes precedence over a duplicate registry package.

- `--local` and `--offline` are aliases for a search that makes no network requests.
  `--registry` searches the package directory only. `--code` implies `--registry`.
- `--symbol` searches public names and signatures. `--code` searches verified registry
  source lines. `--limit` defaults to 10 results per source and accepts 1 through 100.
- `--pure` requires a checked pure authority verdict. `--authority KIND` requires the
  named reached kind. `--allow KIND,...` sets a ceiling on reached kinds.
  `--scope PREFIX` restricts the package scope. The registry applies filters before
  limiting the results.
- `--registry-origin URL` names another package directory by its `https://` origin, and
  `--roots PEM_FILE` trusts a CA bundle for a directory on `127.0.0.1` only. Both also
  apply to `hirsel info`.
- A directory that refuses the query exits 2 with its reason, even when local results exist.
- The JSON v2 read envelope reports `result.query`, `result.mode`, `result.sources`,
  `result.local`, and `result.registry`. `sources.registry.status` is `ok`, `skipped`,
  or `unavailable`. If the directory is unreachable, the default search preserves local
  results, adds a warning to `diagnostics`, and exits 0. Registry-only searches exit 75.
  Locked declarations without compiler-verified authority are marked `unknown`.

`hirsel info TARGET [--interface] [--module MODULE] [--authority] [--deps] [--source PATH] [--registry-origin URL] [--roots PEM_FILE] [--json]`
reads a card for `core`, `std`, a qualified module such as `std.json`, a shipped toolchain
package, a locked dependency alias, or a registry identity such as `hirsel.ai/postgres@1`.
Append `/VERSION` (for example `/1.0.2`) to select an exact registry release.
Local targets are always offline. Registry targets make one request.

`--interface` prints the available checked exports, `--module MODULE` restricts the module,
and `--authority` and `--deps` select details for display. In JSON, the card includes the
available interface, authority, and dependency metadata. Local cards have `install: null`.
The registry may return an interface cursor for a large package. Use `--source PATH` on
its own to read one package-relative source file.

## Adding a dependency

`hirsel add SOURCE... [--as ALIAS] [--allow KIND,...] [--root sha256:HEX] [--workspace | --test] [--plan] [--offline] [--package-store DIR] [--libraries ROOT] [--json]`
binds dependencies in the nearest package manifest and updates `hirsel.lock` by default.
Use `hirsel add ../support --test --as probe` to bind a workspace member in
`tests.dependencies` and `hirsel remove probe --test` to remove it. Both commands
update only the [test lock](packages.md#8-hirsellock) and the package manifest.

The row's key
is the alias, the last component of the package name unless `--as` gives another; the row
holds the package's scoped name, major, root and source. `SOURCE` is an
`https://` URL (one archive), a git source `git+https://HOST/PATH[?dir=DIR][#REF]` or its
shorthand `github:OWNER/REPO[/DIR][@REF]` (a commit, bound by `git` and `rev`; untagged, the
default branch's tip), a repository on this machine at a full commit id,
`git+file:///PATH[?dir=DIR]#COMMIT` or `PATH@COMMIT` with `PATH` starting `/`, `./` or `../`
(read from its git directory, never its work tree; a `PATH` inside the work tree names the
package directory), a `.hpkg` path (inside the workspace bound by its path, outside it put in
the package store and bound to the store), a `sha256:` root already in the package store, a toolchain
`NAME@MAJOR` (a bare name), a listed member's directory, or a scoped registry name with optional major or exact version.
`hirsel add --help` and every refused `SOURCE` list these forms with one example each.

For private HTTPS repositories, set an [exact Git credential route](hdata.md#private-git-credentials)
in your user configuration. No command-line option or package manifest carries
the token. `add`, `update` and online locked fetch use the same binding; verified
copies remain usable in `--frozen` mode without the token file.

New dependency rows use the `hirsel fmt --data` layout. Rebinding an existing row
preserves the bytes outside the edited values ([HDATA editing](hdata.md#editing)).
`add` never moves a root already
bound to the same source; that is `hirsel update`. `--workspace` declares it in the root's
workspace's dependency table and binds the member with `Inherit`. It verifies any archive and
resolves the workspace before publishing the manifest. `--plan` reports the proposed bindings,
file hashes, root and version changes, and export differences. The row's authority ceiling
is exactly the `--allow` list (empty without it). With several sources, each row gets only
the listed kinds its own package reaches, and a listed kind that no source reaches is refused
by name. A package whose authority card reaches a kind outside the list is refused with exit 4 and `error.code: needs_allow`, naming the `--allow` list to
rerun with. A registry add prints its consent card (release, mode, scope proof, card, age,
status, advisories, confusable names). `add` never reads a terminal. Add and update return a v2
operator receipt under `--json`, one object on every exit. Exit 0 means the requested plan or edit succeeded, 1 means a
definitive refusal or failed publication, 2 means invalid or stale input, 4 means `add`
needs `--allow`, and 75 means the edit is blocked. [Packages](packages.md#adding-a-dependency)

## Updating dependencies

`hirsel update [ALIAS|ID[@VERSION]] [--plan] [--package-store DIR] [--libraries ROOT] [--json]`
re-reads the named dependency rows' sources (a git row's `ref`, a URL or archive's bytes),
rebinds rows whose source now yields another root, and, for every identity whose edges do not
agree on one root, selects the highest root every edge accepts and writes it to the root
manifest's [`selections` field](hdata.md#selections). It checks the edited workspace
on an overlay first and writes nothing when the check fails. It prints each changed package's versions and roots, each
library now built against another version than it was published with, and each package's
per-export authority diff, including newly reached kinds and operations with their witness paths. Named registry selection verifies inclusion and replays the status
log under the configured trust policy. Unqualified add and update require the minimum age
set by [`host.registry.min_age_s`](../launch-settings.md#host-registry-min-age-s). An exact
version bypasses age only. A retired pin whose sole fix is younger blocks update and reports the
exact upgrade command. An edit that expands reachable authority within the declared ceiling
requires a decision. Save its JSON receipt to pass it to
`hirsel op decide @RECEIPT.json --decision FILE`.
Update refuses `--locked` and `--frozen`, takes `--offline`, and its exit statuses are
`add`'s except 4. [Packages](packages.md#updating-dependencies)

### Reviewing an editable release

`hirsel update` can carry your own edits to a package through its later releases, and can
retire an edit once a release no longer needs it. You keep the requirement as a test in a
small consumer package. The command works on ordinary directories, whether the package is an
app or a library.

This walkthrough starts with a release named `release-1` whose `display` adds one. You need it
to add two.

```sh
mkdir -p release-1 my-tests
cat > release-1/hirsel.hdata <<'EOF'
pkg_v1.Package(
    name: "example.test/render",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    sources: [("render.hirsel", "render"), ("bonus.hirsel", "render")],
    dependencies: [],
)
EOF
echo 'pub fn display(i: u64) -> u64 { i + 1u64 + bonus() }' > release-1/render.hirsel
echo 'fn bonus() -> u64 { 0u64 }' > release-1/bonus.hirsel
cat > my-tests/hirsel.hdata <<'EOF'
pkg_v1.Package(
    name: "local/consumer",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    sources: [("main.hirsel", "main")],
    dependencies: [],
    tests: Some(Tests(sources: [("laws.hirsel", "main")], root_limit: None, grants: [], runs: [])),
)
EOF
echo 'pub fn main() -> Result[(), Exit] { Ok(()) }' > my-tests/main.hirsel
cat > my-tests/laws.hirsel <<'EOF'
@test
fn adds_two() -> Result[(), ()] { assert(subject.display(2u64) == 4u64); Ok(()) }
EOF
```

The consumer reaches the release through the reserved `subject` alias. Leave that alias out of
its manifest, or bind it by path to the release with no authority. `--customize` rebinds it to
`source/`. Keep the consumer's fixtures beside its tests.

```sh
hirsel update --customize release-1 --checks my-tests -o mine
cd mine
sed -i 's/1u64/2u64/' source/render.hirsel
hirsel test --all consumer --offline
```

The next release makes `bonus` return one. Your edit and that change touch different files and
merge cleanly, but together they add three.

```sh
cp -R ../release-1 ../release-2
sed -i 's/1.0.0/1.1.0/' ../release-2/hirsel.hdata
sed -i 's/0u64/1u64/' ../release-2/bonus.hirsel
hirsel update --incoming ../release-2 --plan
hirsel update --incoming ../release-2 --try -o ../review
hirsel update --review ../review
```

The trial tries the unedited release first. It passes, so the review proposes to retire your
edit and lists `render.hirsel` as a removal. Read the diff, then accept the exact digest on
the review's first line. `--approve-removals` approves every removal listed there. An edit that
merges cleanly with the release's change to the same file is not a removal.

```sh
hirsel update --incoming ../release-2 --draft ../review/source --accept DIGEST \
    --approve-removals -o ../next
cd ../next
hirsel test --all consumer --frozen --package-store packages
```

No local edit is left in `next`, but your test is. A trial of a third release that loses the
behavior reports `unchecked` and cannot be accepted. A release that keeps it passes without
restoring the edit.

Accepting changes source only. It publishes nothing, grants nothing and leaves running apps
alone. Build, publish or [update an installed app](app.md#portable-app-archives) separately.

Every output is a new directory outside the inputs. A failed command writes nothing and leaves
the old workspace usable, so retry it as it was. If an acceptance may have succeeded, inspect
its output before you repeat it.

| Action | What happens |
|---|---|
| `--customize DIR --checks DIR -o OWNER` | Copies the release to `source/` and `base/` and your tests to `consumer/`. If you already edited a copy, name the original release here, then copy your edits into `source/`. |
| `--plan [--incoming DIR]` | Lists your changes, the retained checks and anything missing. With a release, also lists its changes and resolves both graphs. Runs no package code and writes nothing. |
| `--incoming DIR --try -o REVIEW` | Checks and tests the candidates in private copies. Writes only the review directory. |
| `--review REVIEW` | Prints the saved proposal after checking that its source is unchanged. |
| `--try --draft DIR -o REVIEW` | Adds a source directory that you, a colleague or an agent edited to the trial, with or without `--incoming`. `--repair` also applies safe `hirsel fix` edits to a copy. A repair that would change a manifest or grant is refused. |
| `--try --optimize DIR -o REVIEW` | Tries a copy of `source/` in which only function bodies differ. Refuses it unless each body returns the same value as yours for every input. |
| `--try --optimize SELECTION -o REVIEW` | Tries your source with the machine code in a file from [`hirsel optimize select`](#optimize-commands). Refuses it unless the compiler proves that code for the function in your source, or `--proof FILE` does. |
| `--accept DIGEST --draft REVIEW/source` | Checks that every input is unchanged, reruns the final checks and comparisons, and writes that reviewed tree. If the trial had `--incoming DIR`, name the same release. |
| `--review REVIEW --discard DIGEST` | Removes a proposal nobody has changed. |

An owner directory at the root of a Git repository can use `--git-ref refs/hirsel/next` for
the trial and the acceptance, with no `-o` on the acceptance. Accepting then writes one commit
on the current `HEAD` and moves only that ref, and only if both still name the commits the
trial recorded. The index, the branch and open files stay as they are. The commit includes
uncommitted and untracked files under the owner directory. Its author is `user.name` and
`user.email` from the repository's own Git config. Your global Git config is not read. Keep
the owner repository private, and give others only the package in `source/`.

Only the executable bit of a file's permissions is kept.

Optional `consumer/cases.json` lists pure expressions, for example
`["subject.display(2u64)"]`. A trial evaluates each one twice on every version. When only one
side changed an answer, the review proposes the changed answer. When both changed it
differently, the review shows the shortest expression and asks which answer you want. To keep
one, write it as a test in `consumer/` and run a new trial. The earlier digest no longer
applies. A failed or unstable expression leaves the proposal `unchecked`. An expression shows
values only. It does not exercise storage or synchronization.

This workflow never fetches a release, so `--offline` changes nothing. Supply a complete source
directory with a manifest and every file it lists. Symbolic links, special files, foreign
modules, unresolved pins, test grants and extra authority are refused. When the accepted
release is bound as a stock archive, `packages/` holds what `--package-store packages` reads.
[Editable releases](packages.md#editable-releases-and-retained-checks) defines the rules.

`--budget N,WORK,SECONDS,BYTES` defaults to `16,128,300,67108864`. It bounds the distinct
candidates, the checks, test runs and expressions they run, the elapsed seconds, and the bytes
in one tree or output. An unfinished search can still have a checked draft. An empty or failed
test run never allows acceptance.

With `--json`, read the v2 envelope's `result`, whose `schema` is `source-review-v1`. Exit 0
means that the command produced its result, so read `state` too: `editable`, `plan`, `checked`,
`unchecked`, `accepted` or `discarded`. A refusal exits 2. `checks_ran` and `search_unfinished`
qualify a trial. `supplier`, `local`, `incoming`, `consumer`, `compiler`, `workspace` and `git`
identify the inputs. `local_changes`, `supplier_changes`, `changes`, `proposed_diff`,
`unresolved` and `removals` describe the review. Each row of `optimizations` has the function, both
bodies and a `disposition`. A `proposed` or `carried` body is in the candidate, with its
`evidence`. One that is `stale`, `edited`, `absorbed` or `withdrawn` is not kept as an
optimization, and its `reason` says why. `implementations` has the same for machine code: a
`proposed` or `carried` row has the `selection`, the instructions `before` and `after`, and the
`evidence` of the proof, and one that is `stale`, `unproved`, `withdrawn` or `removed` is not kept.
Each row of `trials` has its roles, graph,
checks and observations, or the reason it did not run. `proposed_trial` is the zero-based row
that `candidate` came from. `location`, `digest`, `example` and `next` let another person or
agent continue from the saved review.

#### Optimizing a function without changing it

Suppose that `source/render.hirsel` in the walkthrough also holds this function, and `display`
calls it.

```hirsel
fn low(x: u64) -> u64 { (x & 255u64) & 15u64 }
```

To propose a shorter body, edit a copy of `source/` and try it with `--optimize`. No new release
is needed. Without `--incoming`, the recorded base stands in for one.

```sh
cp -R source ../faster
sed -i 's/(x & 255u64) & 15u64/x \& 15u64/' ../faster/render.hirsel
hirsel update --try --optimize ../faster -o ../faster-review
hirsel update --draft ../faster-review/source --accept DIGEST -o ../optimized
```

The trial compares each edited body with your own version of the function for every input. If
one input gives another value, the command names it and writes no review, whatever your tests
say. The owner directory records the body that you replaced beside the new one. `--plan` lists
both.

At the next release, a trial merges your edits with the replaced bodies in place. It then puts
each optimized body back if it still computes what the merged source computes. When it does not,
the review keeps the merged body and lists `render.hirsel:low` as a removal, which acceptance
refuses without `--approve-removals`. To undo an optimization yourself, put the old body back in
`source/`, or in the copy that you pass to `--optimize`.

The comparison covers a function that takes one `u8`, `u16`, `u32` or `u64` and returns the same
type. Its body can use `&`, `|`, `^`, parentheses, literals, typed `let` bindings, ascriptions and
constants declared in the same file. Everything else is refused, including arithmetic, shifts,
calls, branches and imported constants. The edit can change only function bodies. Use `--draft`
for any other edit.

A comparison proves which value the function returns. The new body is a new
[revision](programs.md#prog-9-code-descriptors) like any edit, and code after it can report
other lines. Nothing here measures speed.

#### Keeping machine code across updates

An owner directory can also hold machine code for functions of your program, for your own version
of them. The program is the package in `consumer/`, so it needs a `main`. Write the code
[from a draft](#optimize-commands), then propose the selection. `--optimize` takes a directory as
source and a file as a selection.

```sh
hirsel optimize extract consumer render.low --release -o ../low-draft
$EDITOR ../low-draft/function.s
hirsel optimize select ../low-draft -o ../low.selection
hirsel update --try --optimize ../low.selection -o ../low-review
hirsel update --draft ../low-review/source --accept DIGEST -o ../tuned
```

The review shows the instructions before and after and what the proof assumes. Its source is your
source, unchanged. Acceptance proves the code again and puts the selection in `selections/`,
at a path made of the package and the function. A function has one selection there, so a new
proposal for it takes the place of the old one. An update never activates it in a build. Name it
in each build that should use it:

```sh
cd ../tuned
hirsel build consumer --release --selection selections/example.test/render@1/render.low -o ../app
```

At the next release, every trial also builds your program and proves each selection for the
function in that candidate. That includes a change in something the function uses. If the code
still does all that the function does, the review carries it, with a selection made again
for the new function. If not, or if the compiler can't decide, the review lists its path as a
removal with the reason, and acceptance needs `--approve-removals`. The merged source is what
counts, so the review never keeps an old behavior to keep the code. To give up a selection, delete
its file. The next acceptance asks you to approve that. Any other edit under `selections/` is
refused.

The tests in `consumer/` and `cases.json` run the code that the compiler makes. The proof is what
covers the selected code.

#### Machine code with a Lean proof

Give the proof of [such a selection](#code-with-a-lean-proof) beside it.

```sh
hirsel update --try --optimize ../power.selection --proof ../power.proof -o ../power-review
hirsel update --draft ../power-review/source --accept DIGEST -o ../tuned
```

Doppio checks the proof in the trial and again in the acceptance, once in each. The review holds
the proof and its own parts, and the digest that you accept covers them. Acceptance puts each at
`selections/proofs/SHA256`. The review and `--plan` name the proof there. The shared parts stay in
the user cache, so a new checkout has to [get them](#getting-the-parts-of-a-proof) once. A build still
takes the selection and the proof by name:

```sh
cd ../tuned
hirsel build consumer --release --selection selections/example.test/bits@1/bits.is_power_of_two \
    --proof selections/proofs/SHA256 -o ../app
```

At the next release, a trial checks each proof that a selection rests on. The code is carried, with
the same proof, while the function in the candidate computes what the theorem is about. If it
doesn't, the review lists the selection as a removal. You can then do one of two things:

- **Prove it again.** Copy the owner directory and put the review's `source/` in place of the copy's.
  Extract the function from the copy's `consumer/`, prove the theorem for that draft, and run the
  trial again with `--proof FILE`. The same code then rests on the new proof. Repeat `--proof`
  for more than one selection.
- **Give the code up.** Accept with `--approve-removals`.

A `--proof` that no selection rests on ends the trial. Acceptance removes a proof that nothing rests on
any more, with its own parts. An edited proof or part is refused, and a deleted one has to be given
again.

If Doppio gives no verdict on a proof, or a part is missing or damaged, the trial or acceptance ends
with status 3 and names the proof. It writes nothing, and the selection stays as it is.

#### Comparing two source files

Library and compiler authors can compare the value that a function returns in any two source files, for example in
CI. It reads the two files, needs no package and writes nothing.

```sh
hirsel optimize compare --before old.hirsel --after new.hirsel --function low --json
```

| Exit | Verdict | Meaning |
|---|---|---|
| 0 | `preserved` | Both bodies return the same value for every input. `table` has the results for all zeros and all ones, which decide every bit. |
| 1 | `differs` | `counterexample` has an input and both results. |
| 2 | | A file or the function cannot be read, or the arguments are wrong. |
| 3 | `unsupported` | The comparison says nothing. `reason` names the first obstacle. |

`before_root` and `after_root` are the SHA-256 digests of the two files. `unchecked` lists what the
verdict leaves open. Neither file is compiled, so check both in their own package too.

## Auditing dependencies

`hirsel audit [DIR] [--release] [--libraries ROOT] [--json]` prints, for every package of the
workspace's closure but the toolchain's, its version, root, source and binding row, every edge
whose effective root differs from the one its publisher tested, and its authority card:
carried authority, reached kinds and verdict. It exits 2 when a row's `authority` does not
cover what its package reaches. For registry roots it checks both logs and reports retirement,
takedown and active OSV advisories. Failure to verify a fresh complete status prefix refuses
the audit. Toolchain bindings, including bundled `std`, contribute no dependency rows. An empty
successful report is expected when the project only uses toolchain packages.
By default audit checks the same test sources and bindings as `hirsel check` and uses the
test lock when one is required. With `--release` it checks production sources and bindings
using `hirsel.lock`.

With `--json`, each card maps every reached kind to one witness call path, for the
package and for each export; the package's paths are the ones the `authority exceeded` refusal
prints. [Registry verification](registry.md#3-the-two-logs) [Packages](packages.md#auditing-dependencies)

Audit checks the pinned releases regardless of their age. When it reports retirement,
`hirsel update --plan` checks for replacements under the configured registry cooldown.
A checkpoint conflict refuses the audit with `registry_trust`. Keep the local checkpoint
when reporting the conflict to the registry operator.

`hirsel audit [DIR] --since REV [--release] [--libraries ROOT] [--json]` compares the workspace's own
packages with their checked public API at Git revision REV, without changing the checkout.
The comparison covers exported modules, functions, constants, records, sums, aliases and
bounds. A module appears with its first public declaration. Type parameters use zero-based
positions. Result anchors also use zero-based positions, so renaming a parameter and its
anchor together leaves the API unchanged. Bodies and comments do not enter the comparison.

In JSON, `result.api.changes` gives each symbol's `change`, `old` and `new` facts
and the known `callers` and `tests` from either revision. A missing side is `null`.
For a function the facts include parameter modes and types, result, `anchor`,
`source_result`, `waits` and `noalloc`. An anchor changing from 0 to 1 means a
different argument must stay borrowed. Impacts describe checked references and may
omit indirect calls. `result.api.status` is `changed`, `unchanged`, `invalid` or
`unsupported`. Read `issues` for incomplete comparisons. If a caller fails to check,
the report keeps changes to independently checked providers and the caller's known
references. An unreadable revision or manifest refuses the command.

`result.authority` reports its own status and `packages`, including newly reached
kinds, newly reached authority-carrying operations (by public name, such as `host.open` or
`host.remove_tree`), and a witness call path for each added kind and added operation. Adding a
new operation under a kind already held is reported with its witness path and does not cause
exit 2; a wider directory or address range using the same operations under a kind already
reached does not show. The command exits 2 on a new kind, loss of a
public `noalloc` promise, a ceiling violation or an incomplete comparison. It reads no
registry status and makes no compatibility verdict.

To compare production sources with the main branch, run

```sh
git fetch origin main
hirsel audit --since origin/main --release --frozen
```

[Packages](packages.md#auditing-dependencies)

## CPU profiles

```text
hirsel prof run PACKAGE [--package-store DIR] [--frozen] [--release] [--entry DEFINITION] [--grant KIND]... [--tasks | --mem[=exact|sampled]] [--budget RULE]... [--budget-file FILE] [--out FILE.hprof] [--set KEY=VALUE] [--pmu LIST] [--kernel] [--debug PATH] [--source-root DIR|BUNDLE] [--json] [-- args...]
hirsel prof exec BINARY [--library-path DIR]... [--vulkan-icd FILE]... [--tasks | --mem[=exact|sampled]] [--budget RULE]... [--budget-file FILE] [--out FILE.hprof] [--set KEY=VALUE] [--pmu LIST] [--kernel] [--debug PATH] [--source-root DIR|BUNDLE] [--json] [-- args...]
hirsel prof attach <PID> [--duration SECS] [--set KEY=VALUE] [--pmu LIST] [--kernel] [--debug PATH] [--source-root DIR|BUNDLE] [--out FILE.hprof]
hirsel prof budget <FILE.hprof|BINARY> [--budget RULE]... [--budget-file FILE] [--json]
hirsel prof replay --tape TAPE [--state DIR] [--entry DEFINITION] [--out FILE.hprof] [--set KEY=VALUE]... [--json]
hirsel prof snapshot <FILE.hprof>
hirsel prof timeline <FILE.hprof> [--start-ns NS] [--end-ns NS] [--limit N] [--json]
hirsel prof view <FILE.hprof> -o FILE.html [--start-ns NS] [--end-ns NS] [--limit N]
hirsel prof symbolize PANIC-LOG IMAGE
hirsel prof residue MODULE --inputs MANIFEST -o FILE -- FUNCTION...
hirsel prof summary <FILE.hprof> [--limit N] [--json]
hirsel prof tail <FILE.hprof> [--limit N] [--json]
hirsel prof schema <FILE.hprof> [--json]
hirsel prof top <FILE.hprof> [--by self|inclusive] [--event NAME] [--group def_path|instance] [--filter GLOB] [--limit N] [--json]
hirsel prof instructions <FILE.hprof> [--debug PATH] [--limit N] [--json]
hirsel prof annotate <FILE.hprof> <DEF_PATH|FILE:LINE> [--start-ns NS] [--end-ns NS] [--code [--debug PATH]] [--limit N] [--json]
hirsel prof peak-mem <FILE.hprof> [--limit N] [--json]
hirsel prof memory <FILE>
hirsel prof stages <FILE.hprof> [--limit N] [--json]
hirsel prof units <FILE.hprof> [--limit N] [--json]
hirsel prof losses <FILE.hprof> [--limit N] [--json]
hirsel prof callers <FILE.hprof> <DEF_OR_SYM> [--depth N] [--json]
hirsel prof callees <FILE.hprof> <DEF_OR_SYM> [--depth N] [--json]
hirsel prof diff <BASE.hprof> <HEAD.hprof> [--by self|inclusive] [--group def_path|instance] [--min-delta-pct PCT] [--limit N] [--base-start-ns NS --base-end-ns NS --head-start-ns NS --head-end-ns NS] [--work-units-base N[:UNIT]] [--work-units-head N[:UNIT]] [--text|--json]
hirsel prof export <FILE.hprof> --format pprof|folded [--mem] --out <PATH>
```

[`prof instructions`](profiling.md#instructions) breaks down sampled instruction
periods by source line and purpose. Record with `--pmu instructions`.

[`prof annotate`](profiling.md#annotate) takes absolute timestamps in nanoseconds.
Either bound selects a window for CPU samples. Machine code (`--code` and `--debug`)
and allocation totals require the whole capture.

`prof run` passes `--release`, `--entry DEFINITION`, `--package-store DIR`,
`--frozen` and each `--grant KIND` to `hirsel build`. It applies capture options
(`--out`, `--tasks`, `--mem`, `--budget`, `--budget-file`, `--pmu`,
`--kernel`, `--debug`, `--json`, and `--set` for `host.prof.cpu_hz`,
`host.prof.stack_bytes`, `host.prof.mem_rate`, `host.prof.recorder_bytes` and
`host.prof.snapshot_after_ns`), and forwards arguments after
`--` to the program. Use `--grant Exec=host` to explicitly approve a package's
declared `HostExec` capability.
With `--budget` or `--budget-file`, `prof run`, `prof exec` and `prof budget`
act as [budget gates](profiling.md#budget-gates) returning `0` on pass, `1` on
guest failure, `2` on invalid rule or inexact capture, and `3` on budget breach.
The native profiler refuses `--record` as an unknown option and any other `--set` key (exit 2 with
`unsupported profiling setting KEY=VALUE`). `prof replay` profiles one
[sealed replay](profiling.md#tape-replay) of a recorded run. It captures the replay's tasks,
clock operations and, when available, user CPU samples. Replay accepts `--set` only for
`host.prof.cpu_hz` and `host.prof.stack_bytes`. Repeat the option to set both.
`prof run --tasks` captures the tasks of a live run on x86-64 Linux; see
[task observations](profiling.md#task-host-stack-and-io-observations). With
`--set host.prof.recorder_bytes=N` as well, `prof run` and `prof exec` make a
[rolling capture](profiling.md#rolling-capture).
For [the offline timeline](profiling.md#offline-timeline), `prof timeline`
emits the plain version-3 timeline JSON object, `--json` wraps that object in an
`{"exit_class":"ok","result":...}` envelope, and `prof view` embeds the plain
version-3 object directly in a self-contained offline HTML report (the viewer at
[hirsel.ai/profiler/](https://hirsel.ai/profiler/) accepts both the plain object
and the `--json` envelope).

`prof summary` names [the largest removable cause](profiling.md#the-largest-removable-cause)
as text. `--json` gives the same as data.

The residue command checks the packages of a corpus manifest. It reports checks in the
named functions and the functions they reach, one tab-separated row per reachable lowered
instruction with a failure edge and per branch arm that leads directly to a raise. Each
row names the function, enclosing loop headers, block, instruction, source location, kind
and the fact that would rule out failure, such as `v7 != 0`. Block, instruction and value
numbers refer to the original lowered body. An empty header field means no loop, `term`
identifies a branch and `-` means no source location was available.

| Kind | Check |
|---|---|
| `arithmetic` | The result fits its type, the divisor is valid or the shift count is in range. |
| `bounds`, `unwrap`, `assert`, `capacity`, `fail`, `raise` | A branch that stops the function, by the cause it raises. |
| `memory` | Address calculation (`Place`) or a drop (`Drop`) succeeds. |
| `step` | The task has a step left (`Tick`). |
| `stack` | A stack check (`Tick` or a branch to a stack raise) succeeds. |
| `call` | The callee does not fail. |

The **outcome** describes the check after `lower.simplify`. A `kept` check still has its
failure edge. A `removed` check lost that edge, folded to a constant or became a jump to
the other arm. The **status** includes one extra `lower.reuse_words` probe. An `open`
check survives both stages. An `implied` check is removed by the end of the probe, so
`implied` with `kept` means only the extra probe removed it.

Either column can say `unknown` when the report cannot trace the check unambiguously,
including a missing or duplicated instruction, a changed failure target or a branch that
now jumps straight to failure. The report describes these two analyses before code
selection. It makes no prediction about native planning or emitted machine code.

See [live capture](profiling.md#linux-sampling), [tape replay](profiling.md#tape-replay),
[memory and budgets](profiling.md#memory-and-budgets),
[profile queries](profiling.md#query-results), and
[runtime archives](profiling.md#runtime-archives).

### Host-sealed secrets

On the operator's machine, generate a random 32-byte recovery key and keep it in
operator-controlled secret storage. `hirsel secret recovery-public` reads its raw
bytes on standard input and prints the public recipient in hex. On the target, run
`hirsel secret init --recovery-recipient HEX --state DIR`. Keep the printed host
recipient with the target's trusted pin. `hirsel secret status` opens the host seal
and reports the active mode, host recipient and recovery recipient. With `--manifest PATH`
(a directory, an `app.hirsel` file or a standalone `.hdata` manifest),
`hirsel secret status` compares the manifest's declared sealed secret bindings against the
host's sealed secret inventory without exposing secret values, reporting each binding as
`present`, `missing` or `stale` (in a human-readable table by default, or structured JSON
with `--json`). It exits `0` when every required manifest binding is `present`, and `1`
when any required binding is `missing`. Use `--manifest PATH --package-store DIR` to
resolve a composition against an explicit local library store.
Commands that access host state accept either
`--state DIR` or the selected local operator context.

```sh
hirsel secret set api_token --state DIR
hirsel secret rotate api_token --state DIR
```

For a local App, select the dev Catalog before the first `hirsel dev` with
`--app PATH`. Use the directory containing `app.hirsel` or the composition file.
The checked dev plan must select a Place. No member, launcher or listener starts
during provisioning.

```sh
hirsel secret init --app . --recovery-recipient HEX
hirsel secret set api_token --app app.hirsel
hirsel secret status --app . --json
hirsel secret rotate api_token --app .
hirsel secret status --app . --manifest app.hirsel --json
hirsel dev app.hirsel
```

`--app`, `--state` and `--context` are mutually exclusive. Only `secret init`
creates missing App state. Stop the App before using any of the four commands.
Each holds the same exclusive lock as `hirsel dev` and refuses a busy Catalog,
a nonprivate directory or a Catalog whose ownership does not match the canonical
workspace and exact App key. `--manifest` with `--app` must select that same
workspace and App. Without `--manifest`, JSON status lists installed names and
generations. `set` and `rotate` also accept `--encrypted` with `--app`.
**`hirsel dev --fresh` discards the Catalog, including its sealed secrets.**

A terminal prompts with echo off. A pipe supplies exact bytes, including any final
newline. Set creates generation 1 and refuses an existing name. Rotate verifies the
current generation and stages its successor. Both verify the staged ciphertext on
the target before replacing the active file. A running process keeps the right it
already received.

To provision from a separate machine, encrypt to the target's pinned public
recipient. Only the resulting envelope needs to be transported. The target checks
the name and generation against the authenticated envelope before installing it.

```sh
hirsel secret encrypt api_token --recipient HEX --generation 1 > api.envelope
hirsel secret set api_token --encrypted --state DIR < api.envelope
```

For rotation, encrypt for the next generation and use `rotate --encrypted`. Back up
`DIR/sealed`, including its recovery envelope. To adopt a restored backup, run
`hirsel secret recover --state DIR` on the replacement host with the raw recovery
key on standard input. Recovery verifies the public recipient before switching the
machine seal. It preserves current application and certificate key generations.

### Offline documentation

`hirsel docs` searches, views, and exports the offline documentation of the running compiler.
It reads the first of these that applies:

| Compiler | Documents | `origin.trust` |
| --- | --- | --- |
| Installed | the signed sidecar in `<Installed.root>/share/hirsel/docs/` | `signed_release` |
| In a kit from `tools/compiler-cycle kit`, with no release stamp | the unsigned sidecar in the kit's `share/hirsel/docs/` | `local_kit` |
| Any other | the built-in guides listed below, commands, flags, individual rules and rule summaries by specification | `embedded` |

An installation whose sidecar is missing is refused; it does not fall back. A compiler with a
release stamp never reads an unsigned sidecar. A kit's sidecar must name the running
compiler's SHA-256, and its blobs are checked as a release's are. If it names another
compiler, the documents built in answer. `result.commit` is `null` when the documents come
from an edited checkout or the compiler has no commit. A standalone compiler can
export its own skill. The full dump and runnable examples need the sidecar.

The compiler resolves `<Installed.root>` from its physical executable path, so extracted
release tarballs, managed toolchain generations, and Homebrew keg installations
(`bin/hirsel -> ../Cellar/hirsel/<ver>/libexec/hirsel`) locate the sidecar identically.

```sh
hirsel docs search "fan out" --section guides
hirsel docs search --json -- --offline
hirsel docs search "test --exact" --section commands
hirsel docs show command/test#exact
hirsel docs show traps --outline
hirsel docs show essentials#lists
hirsel docs show guide/cookbook --brief
hirsel docs show guide/cookbook --outline
hirsel docs show guide/cookbook#append-without-allocating
hirsel docs show list.push
hirsel docs show OWN-7 --json
hirsel docs dump ./hirsel-docs --json
hirsel docs dump ./hirsel --skill
hirsel docs dump ./samples --examples
```

For a subsection, pass its `ID#anchor` from `hirsel docs search` to `hirsel docs show`. The
anchor that GitHub gives the heading and an `<a id>` in the document work too, and so does
`.md` after a guide or specification ID, as in `spec/hdata.md#program`.
On earlier releases without `hirsel docs`, run `hirsel explain primer` offline.

Before reading or decompressing any `.zst` bundle of an installation, `hirsel docs` verifies
`share/hirsel/docs/manifest.v1` against the compiled-in release trust anchor
([signed release statements](release-statements.md#documentation-sidecar-manifest)),
requires exact agreement with the running compiler's release tag and executable SHA-256,
opens sidecar files with `O_NOFOLLOW`, and checks each blob's compressed size and SHA-256
before bounded zstd decompression. The index and section payloads are typed
`std.codec` records for that compiler. Use `docs show --json` and `docs dump`
to consume the documentation independently of its storage format.

#### Search a section or declaration

`hirsel docs search QUERY [--section SECTION] [--limit N] [--package-store DIR] [--json]`
returns the best five documents by default. Choose a limit from 1 through 100.
Quote a multiword query. Place a literal flag after `--` as the last argument.
Use `guides` for recipes and standard library module contracts, `specs` for language
and system specifications, `commands` for CLI usage and flags, `rules` for diagnostics,
or `symbols` for individual declarations.
The `local` and `dep` sections cover the current package and its locked direct dependencies.

The kit builder reads the guides and specifications, extracts public declarations from
the source for core, std, Store and Runner with the interface printer, and takes rule
statements and asserted example names from the compiler's diagnostic catalog. These
are parsed declarations. Use `hirsel inspect` for the checked interface.
`guide/essentials` groups selected declarations by task. Each `command/` page
uses the same command table and option labels as `hirsel help`. Building the
documentation checks the selectors in the task map, agent skill, generated
AGENTS.md and introductory guides against the actual pages and headings.

Search ranks
exact IDs, qualified names, headings and terms in the same section. Punctuation such
as a hyphen separates words in the section index. A hit includes the section anchor
when available. In JSON, `result.total_matches` counts matching documents before the
limit. Pass `hits[i].selector` to `docs show`, or follow the first `next` action
to preview the top hit.

#### Open only what you need

`hirsel docs show ID [--brief|--outline] [--package-store DIR] [--json]` accepts
a whole document or an `ID#anchor`. Use a guide such as `guide/std/sim/fs`, a spec,
a command option such as `command/test#exact`, a declaration such as
`symbol/core@1/list/push`, or a rule such as `rule/OWN-7`.
The short names `primer`, `core.list.push`, `list.push` and `OWN-7` also work.
A name with multiple matches requires a full ID. Built-in IDs take precedence.
The CLI checks the index and reads the one section bundle holding the document.

Use `--brief` to read up to 1,024 bytes of preview and up to twelve child headings, or
`--outline` to list all headings without the body. With neither flag the selection
is complete. An anchored selection keeps the original heading IDs and source line
numbers. In JSON, `result.truncated` indicates omitted body text,
`result.heading_count` counts all headings in the selection, and `next` shows how
to expand the selection. Local selectors are `local/<module>` and
`local/<module>/<name>`. Dependencies use `dep/<alias>/<module>` and
`dep/<alias>/<module>/<name>`.

#### Export Markdown

`hirsel docs dump DIR [--skill|--examples] [--json]` writes a new directory atomically.
Start with `INDEX.md` for the task map and links to each section index.
Authored guides and specifications retain their source paths. Commands,
declarations and rules live under `commands/`, `symbols/` and `rules/`.
The symbol filenames mark uppercase letters
with a preceding `~` so case-insensitive filesystems keep distinct declarations.
`MANIFEST.json` records the release, commit, manifest digest, sections and file count.
Source links to files outside the documentation still require a checkout.

Use `--skill` to write just `DIR/SKILL.md`, the same text as `hirsel docs show guide/skill`.
Use `--examples` for the runnable programs in the primer and `guide/examples`,
with a manifest and expected stdout per program. The `recipes` project also
contains the test examples from the primer, first day and cookbook. Each test
has its own grants. Directory tests get an empty temporary directory and
network grants are limited to IPv4 loopback. The builder derives grants from
the entry and test parameters and refuses unsupported grants.
Open `DIR/INDEX.md` or `guide/runnable` for the commands and expected outcomes.
The cleanup example deliberately fails. The full dump includes the collection
in `examples/`. No export runs code.
JSON output names the entry file in `result.start`. All modes refuse existing
destinations with exit 2 and exclude local and dependency overlays.

When invoked inside a package with `hirsel.hdata` and `hirsel.lock`, `search` and `show`
overlay public Hirsel declarations (`pub fn`, `pub type`, `pub const`) from direct locked
dependencies read-only and offline: `hirsel.lock` is never modified and no network request
is made. Missing local dependency bytes produce a non-fatal warning diagnostic while
built-in documentation stays usable. Third-party prose files (`README.md`, `USAGE.md`,
`AGENTS.md`) are excluded from `search`, `show` and `dump`. Every overlaid dependency entry
is labeled `untrusted_third_party` with its alias, package identity, version, and content root.

Inside a package, `search` and `show` also answer from the current package's saved
sources, including a workspace member found from any directory below it. The overlay
needs no `hirsel.lock`, no dependency bytes, and no successful check: it parses each file
listed in the package's `sources` and extracts its public declarations with their
signatures, `///` comments, module comments, and location (`source_path` is
`<path>:<line>`, relative to the workspace root, or to the package root outside a
workspace). It never type-checks, so a file with a type error still answers. A file that
cannot be read or parsed is omitted; its valid siblings still answer, and a warning names
the omitted file and its first syntax error. When two files declare the same
`<module>/<name>`, the first in path order answers and a warning names the other. Every
current-package entry is labeled with origin `kind: local`, its package identity, version,
directory, and `trust: parsed_unchecked_local`; human output marks it
`local-unchecked:<package>` in `search` and with a "parsed unchecked local source" banner in
`show`. It is never presented as verified: `hirsel inspect --interface` remains the checked
interface, and `dump` writes only the verified built-in corpus.

When `show` cannot find an `ID`, or `search` finds nothing, the command suggests up to five
document IDs. Close spellings of the last segment come first. For a typo in
the last part of `list.push`, suggestions stay in the `list` module. A section filter
also limits the suggestions.
Human output prints them after `did you mean:` on stderr. With `--json`, each is a `next`
action `{"kind": "argv", "argv": ["hirsel", "docs", "show", ID], "summary": "did you
mean"}`, so stdout holds only the envelope. A miss on `show` keeps exit `1` and `search`
keeps exit `0`.

With `--json`, all three commands emit the canonical `v: 2` envelope (`docs search` and
`docs show` use contract `read`; `docs dump` uses contract `execute` with effect
`committed`). Non-fatal overlay notices, including omitted local files, appear in
top-level `diagnostics` with severity `warning`. Distinct offline failures use dedicated codes and exit statuses:

| Condition | `error.code` | Exit |
| --- | --- | --- |
| Installation without `manifest.v1`, or full or example dump without a sidecar | `missing_file` | `66` |
| Validly signed sidecar for another release tag or compiler binary | `release_mismatch` | `1` |
| Bad signature, untrusted signer, hash/size mismatch, symlink, or corrupt zstd | `integrity_failure` | `6` |
| Unknown document ID or anchor | `invalid_input` | `1` |
| Invalid flags or existing `dump` destination | `invalid_input` | `2` |
| Local filesystem I/O failure | `filesystem` | `75` |

Run `hirsel explain index` for the task map (`guide/index`). The compiler embeds
`index`, `primer`, `first-day`, `cookbook`, `skill` and `traps`. These guides work offline without the sidecar.

`hirsel explain` also takes the `guide/...` and `spec/...` IDs of `hirsel docs`, with an
optional `.md` and `#anchor`. It prints a guide that the compiler embeds from there and any
other document from the sidecar. With `--json`, `result` is `{"name": ID, "text": TEXT}`.
An unknown anchor prints the whole document with a warning. Without a sidecar, a
specification shows its rules. A document the compiler does not hold at all is refused with
exit `2`, its URL, and `hirsel explain index`.

`hirsel explain --agent-bundle` prints a single reference containing the task map, the primer,
the usage and description of every command, the ID and title of every rule, and the names of
the `core` and `std` modules that have public declarations. It gives the command that prints
one module's signatures. It takes no topic, `--list` or `--shape`. With `--json`, `result`
is `{"name": "agent-bundle", "text": TEXT}`.

## Proving rules

`hirsel prove [DIR] [--exact NAME | --filter TEXT] [--write OUT] [--json]` proves the `@prove`
rules of the package in `DIR`, in parallel. A normal build never needs Lean, and a proof result
never changes whether or how a program builds.

| Option | Effect |
| --- | --- |
| `--exact NAME` | Prove the one rule named `NAME`: its full name, or its last part when only one rule has it. |
| `--filter TEXT` | Prove the rules whose full name contains `TEXT`. |
| `--write OUT` | Write the generated Lean to `OUT/<module>/<rule>/` and stop. |
| `--json` | Print one `v: 2` JSON envelope with the verdict of every selected rule. |

`--exact` and `--filter` also reach a `@rule`. They cannot be used together.

| Exit status | Meaning |
| --- | --- |
| `0` | Every selected rule was proved, or `--write` wrote its files. |
| `1` | At least one rule is false, with an input on which the real rule fails. |
| `2` | Wrong usage: unknown or conflicting options, no package in `DIR`, or no rule selected. |
| `3` | No rule is false, and at least one was not proved, or the command could not run, as when `hirsel.lock` is missing. |

For each selected rule, the command takes these steps:

1. It runs the rule on generated inputs, as `hirsel test` does. If the rule fails on one, the rule
   is false and Lean never starts.
2. It translates the rule and everything it calls into Lean, under
   `target/prove/lean/<module>/<rule>/`. A construct with no translation is refused with its file
   and line.
3. It checks a proof. If `<module>.proofs.lean` beside `<module>.hirsel` names the rule, that file
   is the proof. Otherwise it is an automatic one, limited to a fixed amount of work and not to an
   amount of time.
4. If the proof does not finish, Lean's bit-level solver looks for an input on which the rule
   fails. An input counts only if the real rule fails on it too. If the real rule passes where Lean
   says it fails, the translation is wrong and the command says so. The solver never counts as a
   proof.
5. Otherwise the rule is not proved. The command prints what is left to prove and names the proof
   file to write.

A rule is proved only if at least one real input satisfies every `given` in it. A rule that fails
only when a reserve is refused, in a way the real program cannot be made to show, is not proved. It
is never called false.

### The proof file

A proof file imports `Hirsel.Statement` and can import other Lean files that sit beside it. It can
prove several rules of its module, and all the rules it names share one generated program. For each
rule it proves a theorem named after the rule, whose type is the generated statement:

```lean
import Hirsel.Statement

theorem Hirsel.Proof.example_test_demo_0.layout.rows_fit :
    Hirsel.Statement.example_test_demo_0.layout.rows_fit := by
  unfold Hirsel.Statement.example_test_demo_0.layout.rows_fit
  ...
```

Module names that start with `Hirsel` are kept for generated files. Of Lean's own library, a proof
file can import the `Init` and `Std` modules, but not `Lean`.

### What makes a proof count

The generated files are compiled and exported on their own, before any proof runs, and `hirsel`
keeps the exported bytes in memory. The proof then runs in a separate process with no network. It
can read the generated files but cannot write them, and nothing it prints or returns is believed.
Only its exported bytes are read, and they count when all of this holds:

- They start with exactly the kept bytes.
- After those bytes, no name is declared a second time, and there is no new `axiom`, `opaque` or
  quotient.
- `Hirsel.Proof.<package>.<module>.<rule>` is a theorem whose type is exactly
  `Hirsel.Statement.<package>.<module>.<rule>`.
- The only axioms are `propext`, `Classical.choice` and `Quot.sound`. A proof that relies on `sorry`,
  `native_decide` or Lean's bit-level solver adds another one, so it does not count.
- Doppio, a proof checker that is itself proved sound, accepts those same bytes.

This all rests on the translation. If the translation of a rule is wrong in a way that makes a false
rule provable, and no generated input makes the real rule fail, the command calls the rule proved.

### The prover pack and the cache

Lean, `leanexport` and Doppio come in one archive, the prover pack, which the first run unpacks into
the user cache. `HIRSEL_PROVE_PACK` names a pack archive on this machine to use instead of fetching
it. A pack with a different digest from the one built into `hirsel` is refused either way. The
command also needs `env`, `bwrap`, `bash`, `tar` and `zstd` in `/usr/bin`.

An accepted proof is remembered in the user cache under one digest of the statement, the generated
Lean, the proof file and the files it imports, the Lean model, the prover pack and the accepted
axioms. Changing any of them checks the proof again. Step 1 runs every time.
