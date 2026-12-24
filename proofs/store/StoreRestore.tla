---------------------------- MODULE StoreRestore ----------------------------
(*
 * Bounded model of a writable restore (STORE-SPEC §15.3) from a source that is read
 * only: retries of one attempt, two processes at once, and a process death or a power
 * cut between any two steps.
 *
 * With Bucket FALSE the target is a Directory (R1 to R5). It holds a work directory, the
 * `EXPORT` fence, the child's packs and its MANIFEST. The child identity is drawn once: a file in the work directory carries
 * it, and the rename of that file to `EXPORT` is the fence. Each name has the value
 * a process sees and the value on disk; a power cut picks either, name by name,
 * but takes the rename whole.
 *
 * A retry has the same attempt and boundary, as the pinned token requires. Another
 * attempt finds the target taken.
 *
 * With Bucket TRUE the target is a prefix (`restore_bucket_staged`,
 * `restore_emit_bucket`). It holds the reservation, which names the child, the child's
 * packs, one object for its locator, MANIFEST and CHECKPOINT, and `head`. Every create is
 * If-None-Match. A sent create or DELETE stays on the wire: it can land at any later time
 * and more than once, also after its sender died or was told nothing, so no step uses its
 * reply. A pack can also land damaged with its right size. Every object's name carries a
 * digest over the child's identity, so two children never share one. Process 3 restores
 * another attempt. Then the child's writer opens it, moves on and cleans the first
 * objects up, or the Place is retired and swept.
 *
 * Not modelled: planning, the bytes of the image (StoreCapture), sealed sources and
 * their staging, the byte budget of a funded fork, multipart uploads (one can end only as
 * a create that lands or doesn't), pack pools, and erased bytes that a late create brings
 * back below a tombstone (§12.2).
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS Procs, Parts, MaxCrash, Bucket, Mutant

Mutants == {"none", "fence_unsynced", "retry_trusts_fence", "manifest_before_parts", "unfence_before_sync",
            "return_unsynced", "no_lock", "trust_reply", "trust_presence", "head_overwrites",
            "conflict_is_success", "trust_own_id", "release_early", "any_attempt",
            "sweep_untombed"}
ASSUME Mutant \in Mutants /\ Bucket \in BOOLEAN

\* The target's names. An id of 0 means absent; `part` and `man` hold the child's id.
Empty == [work |-> 0, export |-> 0, part |-> [i \in 1..Parts |-> 0], man |-> 0]

\* The prefix. Packs and the MANIFEST are per child: 0 absent, 1 whole, 2 damaged.
Tomb == 99
Ids == 1..(Cardinality(Procs) + MaxCrash)
Prefix == [res |-> 0, part |-> [c \in Ids |-> [i \in 1..Parts |-> 0]],
           man |-> [c \in Ids |-> 0], head |-> 0]
Attempt(p) == IF p = 3 THEN 2 ELSE 1

VARIABLES
    vis,        \* the target as a process sees it
    dsk,        \* the target after a power cut that loses every unsynced change
    ids,        \* identities drawn
    lock,       \* the process that holds LOCK, or 0
    pc, id,     \* per process
    done,       \* identities returned with success
    crashes,
    obj,        \* the prefix as the provider holds it
    wire,       \* creates and DELETEs sent
    owner,      \* the attempt each identity was drawn for
    served,     \* the child's writer has opened it and moved on
    headed      \* identities that `head` has held

pre == <<obj, wire, owner, served, headed>>
vars == <<vis, dsk, ids, lock, pc, id, done, crashes, pre>>

Init ==
    /\ vis = Empty /\ dsk = Empty /\ ids = 0 /\ lock = 0
    /\ pc = [p \in Procs |-> "start"] /\ id = [p \in Procs |-> 0]
    /\ done = {} /\ crashes = 0
    /\ obj = Prefix /\ wire = {} /\ owner = [c \in Ids |-> 0] /\ served = FALSE
    /\ headed = {}

Go(p, s) == pc' = [pc EXCEPT ![p] = s]

\* Under LOCK: what an earlier try of this attempt left decides where to go on.
Reserve(p) ==
    /\ pc[p] = "start"
    /\ lock = 0 \/ Mutant = "no_lock"
    /\ lock' = p
    /\ IF vis.export # 0
       THEN /\ id' = [id EXCEPT ![p] = vis.export]
            /\ Go(p, IF Mutant = "retry_trusts_fence" THEN "write" ELSE "fence_sync")
            /\ UNCHANGED <<vis, dsk, ids>>
       ELSE IF vis.man # 0
       THEN /\ id' = [id EXCEPT ![p] = vis.man] /\ Go(p, "last_sync")
            /\ UNCHANGED <<vis, dsk, ids>>
       ELSE IF vis.work # 0
       THEN /\ id' = [id EXCEPT ![p] = vis.work] /\ Go(p, "fence")
            /\ dsk' = [dsk EXCEPT !.work = vis.work]
            /\ UNCHANGED <<vis, ids>>
       ELSE /\ ids' = ids + 1 /\ id' = [id EXCEPT ![p] = ids + 1]
            /\ vis' = [vis EXCEPT !.work = ids + 1]
            /\ dsk' = [dsk EXCEPT !.work = ids + 1]
            /\ Go(p, "fence")
    /\ UNCHANGED <<done, crashes>>

\* R3: the fence, then the directory sync. A retry that finds the fence syncs too:
\* the try that renamed it may have died before its own sync.
Fence(p) ==
    /\ pc[p] = "fence"
    /\ vis' = [vis EXCEPT !.export = id[p], !.work = 0]
    /\ Go(p, IF Mutant = "fence_unsynced" THEN "write" ELSE "fence_sync")
    /\ UNCHANGED <<dsk, ids, lock, id, done, crashes>>

FenceSync(p) ==
    /\ pc[p] = "fence_sync" /\ dsk' = vis /\ Go(p, "write")
    /\ UNCHANGED <<vis, ids, lock, id, done, crashes>>

\* The child's packs, then its MANIFEST. A retry writes them again.
WritePart(p, i) ==
    /\ pc[p] = "write" /\ vis.part[i] # id[p]
    /\ vis' = [vis EXCEPT !.part[i] = id[p]]
    /\ UNCHANGED <<dsk, ids, lock, pc, id, done, crashes>>

WriteMan(p) ==
    /\ pc[p] = "write"
    /\ (\A i \in 1..Parts : vis.part[i] = id[p]) \/ Mutant = "manifest_before_parts"
    /\ vis' = [vis EXCEPT !.man = id[p]]
    /\ Go(p, IF Mutant = "unfence_before_sync" THEN "unfence" ELSE "sync")
    /\ UNCHANGED <<dsk, ids, lock, id, done, crashes>>

SyncChild(p) ==
    /\ pc[p] = "sync" /\ dsk' = vis /\ Go(p, "unfence")
    /\ UNCHANGED <<vis, ids, lock, id, done, crashes>>

\* R5.
Unfence(p) ==
    /\ pc[p] = "unfence"
    /\ vis' = [vis EXCEPT !.export = 0]
    /\ Go(p, IF Mutant = "return_unsynced" THEN "return" ELSE "last_sync")
    /\ UNCHANGED <<dsk, ids, lock, id, done, crashes>>

LastSync(p) ==
    /\ pc[p] = "last_sync" /\ dsk' = vis /\ Go(p, "return")
    /\ UNCHANGED <<vis, ids, lock, id, done, crashes>>

Return(p) ==
    /\ pc[p] = "return"
    /\ done' = done \cup {id[p]} /\ Go(p, "end")
    /\ lock' = IF lock = p THEN 0 ELSE lock
    /\ UNCHANGED <<vis, dsk, ids, id, crashes>>

\* A process dies. It or another tries again.
Die(p) ==
    /\ pc[p] \notin {"start", "end"} /\ crashes < MaxCrash /\ crashes' = crashes + 1
    /\ Go(p, "start") /\ lock' = IF lock = p THEN 0 ELSE lock
    /\ UNCHANGED <<vis, dsk, ids, id, done>>

\* After a power cut each unsynced name has its old value or its new one.
Cut(fenceNew, parts, manNew) ==
    LET now == [work |-> IF fenceNew THEN vis.work ELSE dsk.work,
                export |-> IF fenceNew THEN vis.export ELSE dsk.export,
                part |-> [i \in 1..Parts |-> IF i \in parts THEN vis.part[i] ELSE dsk.part[i]],
                man |-> IF manNew THEN vis.man ELSE dsk.man]
    IN /\ crashes < MaxCrash /\ crashes' = crashes + 1
       /\ vis' = now /\ dsk' = now /\ lock' = 0
       /\ pc' = [p \in Procs |-> "start"]
       /\ UNCHANGED <<ids, id, done>>

Directory ==
    \/ \E p \in Procs :
         \/ Reserve(p) \/ Fence(p) \/ FenceSync(p) \/ WriteMan(p) \/ SyncChild(p)
         \/ Unfence(p) \/ LastSync(p) \/ Return(p) \/ Die(p)
         \/ \E i \in 1..Parts : WritePart(p, i)
    \/ \E f, m \in BOOLEAN, s \in SUBSET (1..Parts) : Cut(f, s, m)

-----------------------------------------------------------------------------
\* A Bucket target.

Same == UNCHANGED <<vis, dsk, lock>>
Mine(p, c) == owner[c] = Attempt(p) \/ Mutant = "any_attempt"
Try(p) == Go(p, "start") /\ id' = [id EXCEPT ![p] = 0]
Fail(p) == Go(p, "end") /\ id' = [id EXCEPT ![p] = 0]
Send(m) == wire' = wire \cup {m}
Keys(o) == {<<c, i>> \in Ids \X (0..Parts) : IF i = 0 THEN o.man[c] # 0 ELSE o.part[c][i] # 0}

\* `restore_bucket_published`: a serving head answers before anything else.
Look(p) ==
    /\ pc[p] = "start"
    /\ IF obj.head = 0 THEN Go(p, "reserve") /\ UNCHANGED id
       ELSE IF obj.head # Tomb /\ Mine(p, obj.head)
       THEN Go(p, "return") /\ id' = [id EXCEPT ![p] = obj.head]
       ELSE Fail(p)
    /\ UNCHANGED <<ids, done, crashes, pre>>

\* `reserve_bucket_child`: the reservation read, or none.
Resume(p) ==
    /\ pc[p] = "reserve"
    /\ IF obj.res = 0 THEN Go(p, "list") /\ UNCHANGED id
       ELSE IF Mine(p, obj.res) THEN Go(p, "upload") /\ id' = [id EXCEPT ![p] = obj.res]
       ELSE Fail(p)
    /\ UNCHANGED <<ids, done, crashes, pre>>

\* `restore_check_keys` finds the prefix empty. Then an identity is drawn and its create sent.
Draw(p) ==
    /\ pc[p] = "list"
    /\ IF obj.res # 0 \/ obj.head # 0 \/ Keys(obj) # {}
       THEN Fail(p) /\ UNCHANGED <<ids, pre>>
       ELSE /\ ids < Cardinality(Ids) /\ ids' = ids + 1
            /\ id' = [id EXCEPT ![p] = ids + 1]
            /\ owner' = [owner EXCEPT ![ids + 1] = Attempt(p)]
            /\ Send(<<"res", ids + 1, 0>>)
            /\ Go(p, IF Mutant = "trust_own_id" THEN "upload" ELSE "reread")
            /\ UNCHANGED <<obj, served, headed>>
    /\ UNCHANGED <<done, crashes>>

\* The reservation is read back whatever the reply was.
Reread(p) ==
    /\ pc[p] = "reread"
    /\ IF obj.res # 0 /\ Mine(p, obj.res)
       THEN Go(p, "upload") /\ id' = [id EXCEPT ![p] = obj.res]
       ELSE Fail(p)
    /\ UNCHANGED <<ids, done, crashes, pre>>

\* `restore_upload_pack`, `history_create_manifest`, `history_create`: one create for each
\* object that a probe didn't find. The MANIFEST and CHECKPOINT follow the packs' readback.
Upload(p) ==
    /\ pc[p] = "upload"
    /\ wire' = wire \cup {<<"part", id[p], i>> : i \in {j \in 1..Parts : obj.part[id[p]][j] = 0}}
    /\ Go(p, "check")
    /\ UNCHANGED <<ids, id, done, crashes, obj, owner, served, headed>>

PartsRead(p) ==
    \A i \in 1..Parts : \/ obj.part[id[p]][i] = 1
                        \/ Mutant = "trust_reply" /\ obj.part[id[p]][i] = 0
                        \/ Mutant = "trust_presence" /\ obj.part[id[p]][i] = 2

\* `restore_verify_pack_batch`: every byte of every pack, read from the destination.
Check(p) ==
    /\ pc[p] = "check"
    /\ IF PartsRead(p) THEN Go(p, "graph") /\ Send(<<"man", id[p], 0>>) /\ UNCHANGED id
       ELSE Fail(p) /\ UNCHANGED wire
    /\ UNCHANGED <<ids, done, crashes, obj, owner, served, headed>>

\* `restore_read_bucket_graph`, `restore_check_keys` with this child's names, then the
\* conditional create of `head`.
Publish(p) ==
    /\ pc[p] = "graph"
    /\ IF /\ obj.man[id[p]] = 1 /\ PartsRead(p)
          /\ obj.head = 0 /\ \A k \in Keys(obj) : k[1] = id[p]
       THEN /\ Go(p, "decide") /\ UNCHANGED id
            /\ wire' = wire \cup {<<"head", id[p], 0>>}
                   \cup IF Mutant = "release_early" THEN {<<"free", 0, 0>>} ELSE {}
       ELSE Try(p) /\ UNCHANGED wire
    /\ UNCHANGED <<ids, done, crashes, obj, owner, served, headed>>

\* `restore_publish_head`: applied, refused or undecided, the head itself decides.
Decide(p) ==
    /\ pc[p] = "decide"
    /\ IF obj.head = id[p] \/ (Mutant = "conflict_is_success" /\ obj.head # 0)
       THEN Go(p, "release") /\ UNCHANGED id
       ELSE Fail(p)
    /\ UNCHANGED <<ids, done, crashes, pre>>

\* `publish_staged_bucket` erases the reservation and ignores the reply.
Release(p) ==
    /\ pc[p] = "release" /\ Send(<<"free", 0, 0>>) /\ Go(p, "return")
    /\ UNCHANGED <<ids, id, done, crashes, obj, owner, served, headed>>

Answer(p) ==
    /\ pc[p] = "return" /\ Go(p, "end")
    /\ done' = done \cup {<<Attempt(p), id[p]>>}
    /\ UNCHANGED <<ids, id, crashes, pre>>

\* A process that failed, or died with its requests still on the wire, is started again.
Again(p) ==
    /\ pc[p] # "start" /\ ~(pc[p] = "end" /\ id[p] # 0)
    /\ crashes < MaxCrash /\ crashes' = crashes + 1
    /\ Try(p) /\ UNCHANGED <<ids, done, pre>>

\* A request lands. A create finds its name absent, or changes nothing.
Land(m, how) ==
    /\ m \in wire
    /\ obj' = CASE m[1] = "res" /\ obj.res = 0 -> [obj EXCEPT !.res = m[2]]
                [] m[1] = "free" -> [obj EXCEPT !.res = 0]
                [] m[1] = "part" /\ obj.part[m[2]][m[3]] = 0 -> [obj EXCEPT !.part[m[2]][m[3]] = how]
                [] m[1] = "man" /\ obj.man[m[2]] = 0 -> [obj EXCEPT !.man[m[2]] = 1]
                [] m[1] = "head" /\ (obj.head = 0 \/ Mutant = "head_overwrites") ->
                       [obj EXCEPT !.head = m[2]]
                [] OTHER -> obj
    /\ obj' # obj
    \* A writer's own later head is not this genesis one.
    /\ served' = (served /\ m[1] # "head")
    /\ headed' = headed \cup ({obj'.head} \cap Ids)
    /\ UNCHANGED <<ids, pc, id, done, crashes, wire, owner>>

\* The child's writer claims it, cuts, and its cleanup removes the first objects.
Serve ==
    /\ obj.head \in Ids /\ ~served /\ served' = TRUE
    /\ obj' = [obj EXCEPT !.part[obj.head] = [i \in 1..Parts |-> 0], !.man[obj.head] = 0]
    /\ UNCHANGED <<ids, pc, id, done, crashes, wire, owner, headed>>

\* A Place that was given up, founded or not: the tombstone takes `head`, then a sweep takes
\* the rest (StoreErase).
Remove ==
    /\ obj.head # Tomb /\ Keys(obj) # {}
    /\ obj' = IF Mutant = "sweep_untombed" THEN [Prefix EXCEPT !.head = obj.head]
              ELSE [Prefix EXCEPT !.head = Tomb]
    /\ UNCHANGED <<ids, pc, id, done, crashes, wire, owner, served, headed>>

InBucket ==
    \/ \E p \in Procs :
         \/ Look(p) \/ Resume(p) \/ Draw(p) \/ Reread(p) \/ Upload(p) \/ Check(p)
         \/ Publish(p) \/ Decide(p) \/ Release(p) \/ Answer(p) \/ Again(p)
    \/ \E m \in wire : Land(m, 1) \/ (m[1] = "part" /\ Land(m, 2))
    \/ Serve \/ Remove

Next ==
    \/ ~Bucket /\ Directory /\ UNCHANGED pre
    \/ Bucket /\ InBucket /\ Same

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety.

\* An ordinary open refuses a fenced target. Without a fence it finds no store or a whole one.
OpenWhole ==
    vis.export = 0 /\ vis.man # 0 => \A i \in 1..Parts : vis.part[i] = vis.man
\* Every success of one attempt names the same child.
OneChild == Cardinality(done) <= 1
\* After a success the child opens, also after a power cut.
DoneStays ==
    ~Bucket => \A c \in done : /\ vis.export = 0 /\ vis.man = c
                              /\ dsk.export = 0 /\ dsk.man = c

\* `OpenWhole` for a Bucket: a serving head's own first objects are all there and whole.
HeadWhole ==
    obj.head \in Ids /\ ~served =>
        obj.man[obj.head] = 1 /\ \A i \in 1..Parts : obj.part[obj.head][i] = 1
\* A success names a child of its own attempt that `head` held, and the prefix holds that
\* child or its tombstone from then on.
BucketDone ==
    Bucket => \A d \in done : (d[1] = owner[d[2]]) /\ d[2] \in headed /\ obj.head \in {d[2], Tomb}
\* Until `head` is there, the objects in the prefix belong to the child the reservation names,
\* so a retry can go on.
Resumable == obj.head = 0 => \A k \in Keys(obj) : obj.res = k[1]

\* Reachability witnesses (violated means reached).
NoRetryFenced  == ~(crashes > 0 /\ \E p \in Procs : pc[p] = "unfence")
NoRetryDone    == ~(crashes > 0 /\ done = {} /\ vis.man # 0 /\ vis.export = 0 /\ \A p \in Procs : pc[p] = "start")
NoFenceBack    == ~(crashes > 0 /\ vis.export # 0 /\ vis.man # 0 /\ dsk = vis /\ \A p \in Procs : pc[p] = "start")
NoBothReturn   == ~(\A p \in Procs : pc[p] = "end")
NoKeptId       == ~(crashes > 0 /\ ids = 1 /\ \E p \in Procs : pc[p] = "fence" /\ vis.export = 0)
NoLateHead    == ~(obj.head \in Ids /\ done = {} /\ crashes > 0 /\ \A p \in Procs : pc[p] = "start")
NoLostReply   == ~(\E p \in Procs : pc[p] = "end" /\ id[p] = 0 /\ obj.res # 0 /\ Keys(obj) = {} /\ obj.head = 0)
NoSecondDone  == ~(served /\ obj.head \in Ids /\ \E p, q \in Procs : p # q /\ pc[p] = "end" /\ pc[q] = "return")
NoTombStops   == ~(obj.head = Tomb /\ done = {} /\ \E m \in wire : m[1] = "head")
NoDamage      == ~(\E p \in Procs : pc[p] = "check" /\ \E i \in 1..Parts : obj.part[id[p]][i] = 2)
NoOtherWaits  == ~(obj.head \in Ids /\ \E p, q \in Procs : Attempt(p) # Attempt(q) /\ pc[p] = "end" /\ pc[q] = "return" /\ id[p] = 0)
=============================================================================
