---------------------------- MODULE StoreRestore ----------------------------
(*
 * Bounded model of a writable restore into a Directory (STORE-SPEC §15.3, R1 to
 * R5) from a source that is read only: retries of one attempt, two processes at
 * once, and a process death or a power cut between any two steps.
 *
 * The target holds a work directory, the `EXPORT` fence, the child's packs and its
 * MANIFEST. The child identity is drawn once: a file in the work directory carries
 * it, and the rename of that file to `EXPORT` is the fence. Each name has the value
 * a process sees and the value on disk; a power cut picks either, name by name,
 * but takes the rename whole.
 *
 * A retry has the same attempt and boundary, as the pinned token requires. Another
 * attempt finds the target taken.
 *
 * Not modelled: planning, the bytes of the image (StoreCapture), sealed sources and
 * their staging, funded forks, and Bucket targets (§12.3's genesis covers `head`).
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS Procs, Parts, MaxCrash, Mutant

Mutants == {"none", "fence_unsynced", "retry_trusts_fence", "manifest_before_parts", "unfence_before_sync",
            "return_unsynced", "no_lock"}
ASSUME Mutant \in Mutants

\* The target's names. An id of 0 means absent; `part` and `man` hold the child's id.
Empty == [work |-> 0, export |-> 0, part |-> [i \in 1..Parts |-> 0], man |-> 0]

VARIABLES
    vis,        \* the target as a process sees it
    dsk,        \* the target after a power cut that loses every unsynced change
    ids,        \* identities drawn
    lock,       \* the process that holds LOCK, or 0
    pc, id,     \* per process
    done,       \* identities returned with success
    crashes

vars == <<vis, dsk, ids, lock, pc, id, done, crashes>>

Init ==
    /\ vis = Empty /\ dsk = Empty /\ ids = 0 /\ lock = 0
    /\ pc = [p \in Procs |-> "start"] /\ id = [p \in Procs |-> 0]
    /\ done = {} /\ crashes = 0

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

Next ==
    \/ \E p \in Procs :
         \/ Reserve(p) \/ Fence(p) \/ FenceSync(p) \/ WriteMan(p) \/ SyncChild(p)
         \/ Unfence(p) \/ LastSync(p) \/ Return(p) \/ Die(p)
         \/ \E i \in 1..Parts : WritePart(p, i)
    \/ \E f, m \in BOOLEAN, s \in SUBSET (1..Parts) : Cut(f, s, m)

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
    \A c \in done : /\ vis.export = 0 /\ vis.man = c
                    /\ dsk.export = 0 /\ dsk.man = c

\* Reachability witnesses (violated means reached).
NoRetryFenced  == ~(crashes > 0 /\ \E p \in Procs : pc[p] = "unfence")
NoRetryDone    == ~(crashes > 0 /\ done = {} /\ vis.man # 0 /\ vis.export = 0 /\ \A p \in Procs : pc[p] = "start")
NoFenceBack    == ~(crashes > 0 /\ vis.export # 0 /\ vis.man # 0 /\ dsk = vis /\ \A p \in Procs : pc[p] = "start")
NoBothReturn   == ~(\A p \in Procs : pc[p] = "end")
NoKeptId       == ~(crashes > 0 /\ ids = 1 /\ \E p \in Procs : pc[p] = "fence" /\ vis.export = 0)
=============================================================================
