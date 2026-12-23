------------------------------ MODULE StoreHold ------------------------------
(*
 * Bounded model of publication holds and their export (docs/spec/launch.md
 * CAC-4, `core/programs/store/store-publication.hirsel`).
 *
 * A Store version holds the hold rows, a count for each member and the stored
 * copy each member names. Retain and release each write one durable cut, then
 * install it and answer. An ordinary commit moves the version without a sync, so a
 * crash can lose it. An export reads its hold row and takes its Snapshot, then
 * reads one member at a time while the owner goes on. Collection frees a copy
 * that no version in use names.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxVer, MaxHolds, MaxCrash, Mutant

Roots == {"a", "b"}
Members == {1, 2, 3}
\* The two closures share member 2.
Closure(r) == IF r = "a" THEN {1, 2} ELSE {2, 3}
NoRoot == "none"
Vers == 1..MaxVer

VARIABLES
    mem,       \* the owner's version: [ver, holds, refs, copy]; copy 0 is none
    disk,      \* the version recovery opens
    cut,       \* the cut written but not yet answered: [kind, n]
    store,     \* stored copies: <<member, version that wrote it>>
    given,     \* references a retain has answered with
    released,  \* references a release has answered for
    exp,       \* the export: [st, n, root, snap, read, swept]
    crashes

vars == <<mem, disk, cut, store, given, released, exp, crashes>>

Empty == [ver |-> 0, holds |-> [n \in Vers |-> NoRoot],
          refs |-> [m \in Members |-> 0], copy |-> [m \in Members |-> 0]]
NoCut == [kind |-> "none", n |-> 0]
NoExport == [st |-> "none", n |-> 0, root |-> NoRoot, snap |-> Empty, read |-> {},
             swept |-> FALSE]

Live(v) == {n \in Vers : v.holds[n] # NoRoot}
Copies(v) == {<<m, v.copy[m]>> : m \in {k \in Members : v.copy[k] # 0}}

Init ==
    /\ mem = Empty /\ disk = Empty /\ cut = NoCut /\ store = {}
    /\ given = {} /\ released = {} /\ exp = NoExport /\ crashes = 0

\* An ordinary commit, not yet durable.
Commit ==
    /\ cut = NoCut /\ mem.ver < MaxVer
    /\ mem' = [mem EXCEPT !.ver = @ + 1]
    /\ UNCHANGED <<disk, cut, store, given, released, exp, crashes>>

\* The hold is numbered by the version its cut makes.
Retain(r) ==
    /\ cut = NoCut /\ mem.ver < MaxVer /\ Cardinality(Live(mem)) < MaxHolds
    /\ LET n == mem.ver + 1
           new == {m \in Closure(r) : mem.refs[m] = 0}
       IN
       /\ disk' = [ver |-> n,
                   holds |-> [mem.holds EXCEPT ![n] = r],
                   refs |-> [m \in Members |-> mem.refs[m] + IF m \in Closure(r) THEN 1 ELSE 0],
                   copy |-> [m \in Members |-> IF m \in new THEN n ELSE mem.copy[m]]]
       /\ store' = store \cup {<<m, n>> : m \in new}
       /\ cut' = [kind |-> "retain", n |-> n]
    /\ UNCHANGED <<mem, given, released, exp, crashes>>

\* A member's copy goes with the last hold that names it.
\* Mutant drops_shared: release drops every member of its hold.
Release(n) ==
    /\ cut = NoCut /\ mem.ver < MaxVer /\ n \in given /\ mem.holds[n] # NoRoot
    /\ LET mine == Closure(mem.holds[n])
           gone == {m \in mine : mem.refs[m] = 1 \/ Mutant = "drops_shared"}
       IN
       disk' = [ver |-> mem.ver + 1,
                holds |-> [mem.holds EXCEPT ![n] = NoRoot],
                refs |-> [m \in Members |-> IF m \in gone THEN 0
                                            ELSE IF m \in mine THEN mem.refs[m] - 1
                                            ELSE mem.refs[m]],
                copy |-> [m \in Members |-> IF m \in gone THEN 0 ELSE mem.copy[m]]]
    /\ cut' = [kind |-> "release", n |-> n]
    /\ UNCHANGED <<mem, store, given, released, exp, crashes>>

Answer ==
    /\ cut # NoCut
    /\ mem' = disk
    /\ given' = IF cut.kind = "retain" THEN given \cup {cut.n} ELSE given
    /\ released' = IF cut.kind = "release" THEN released \cup {cut.n} ELSE released
    /\ cut' = NoCut
    /\ UNCHANGED <<disk, store, exp, crashes>>

\* A released or unknown reference opens nothing. The hold row and the Snapshot are
\* one read.
\* Mutant split_acquire: the Snapshot is taken in a later step.
Acquire(n) ==
    /\ exp.st = "none" /\ cut = NoCut /\ n \in given /\ mem.holds[n] # NoRoot
    /\ exp' = [NoExport EXCEPT !.st = IF Mutant = "split_acquire" THEN "header" ELSE "open",
                               !.n = n, !.root = mem.holds[n], !.snap = mem]
    /\ UNCHANGED <<mem, disk, cut, store, given, released, crashes>>

TakeSnapshot ==
    /\ exp.st = "header" /\ cut = NoCut
    /\ exp' = [exp EXCEPT !.st = "open", !.snap = mem]
    /\ UNCHANGED <<mem, disk, cut, store, given, released, crashes>>

\* Mutant reads_live: a member is read from the owner's current version.
Read(m) ==
    /\ exp.st = "open" /\ m \in Closure(exp.root) \ exp.read
    /\ LET from == IF Mutant = "reads_live" THEN mem ELSE exp.snap
           read == exp.read \cup {m}
       IN
       exp' = IF <<m, from.copy[m]>> \notin store
              THEN [exp EXCEPT !.st = "damaged"]
              ELSE [exp EXCEPT !.read = read,
                               !.st = IF read = Closure(exp.root) THEN "done" ELSE "open"]
    /\ UNCHANGED <<mem, disk, cut, store, given, released, crashes>>

\* Cancelled, or finished and dropped.
Drop ==
    /\ exp.st # "none"
    /\ exp' = NoExport
    /\ UNCHANGED <<mem, disk, cut, store, given, released, crashes>>

Collect(c) ==
    /\ c \in store \ (Copies(mem) \cup Copies(disk))
    /\ exp.st = "open" => c \notin Copies(exp.snap)
    /\ store' = store \ {c}
    /\ exp' = IF exp.st = "open" /\ exp.n \in released THEN [exp EXCEPT !.swept = TRUE] ELSE exp
    /\ UNCHANGED <<mem, disk, cut, given, released, crashes>>

\* Recovery opens the last durable version and numbers on from it.
\* Mutant reuses_version: it numbers on from the newest hold row.
Crash ==
    /\ crashes < MaxCrash
    /\ LET newest == IF Live(disk) = {} THEN 0
                     ELSE CHOOSE n \in Live(disk) : \A k \in Live(disk) : k <= n
           opened == IF Mutant = "reuses_version" THEN [disk EXCEPT !.ver = newest] ELSE disk
       IN mem' = opened /\ disk' = opened
    /\ cut' = NoCut /\ exp' = NoExport /\ crashes' = crashes + 1
    /\ UNCHANGED <<store, given, released>>

Next ==
    \/ Commit \/ Answer \/ TakeSnapshot \/ Drop \/ Crash
    \/ \E r \in Roots : Retain(r)
    \/ \E n \in Vers : Release(n) \/ Acquire(n)
    \/ \E m \in Members : Read(m)
    \/ \E c \in store : Collect(c)

Spec == Init /\ [][Next]_vars

\* An open export's Snapshot has its hold and every member.
AcquiredWhole ==
    exp.st = "open" =>
        /\ exp.snap.holds[exp.n] = exp.root
        /\ \A m \in Closure(exp.root) : exp.snap.copy[m] # 0

\* An acquired export never misses a member.
ExportReads == exp.st # "damaged"

\* No later version resolves a released reference.
ReleasedStaysGone == \A n \in released : mem.holds[n] = NoRoot /\ disk.holds[n] = NoRoot

\* Every hold keeps its members, counted once for each hold.
HeldKept ==
    \A v \in {mem, disk} :
        /\ \A n \in Live(v) : \A m \in Closure(v.holds[n]) : <<m, v.copy[m]>> \in store
        /\ \A m \in Members :
              v.refs[m] = Cardinality({n \in Live(v) : m \in Closure(v.holds[n])})

\* Witnesses: an export finishes after its hold was released, and after collection
\* ran past it.
NoReleaseUnderExport == ~(exp.st = "done" /\ exp.n \in released)
NoCollectUnderExport == ~(exp.st = "done" /\ exp.swept)

=============================================================================
