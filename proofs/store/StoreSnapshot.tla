--------------------------- MODULE StoreSnapshot ---------------------------
(*
 * Bounded model of Snapshots held by a writer's readers while it checkpoints,
 * compacts and removes packs (STORE-SPEC §13.5 "Holder leases", "Expiry is not
 * a cache event" and "Promoting a historical Snapshot").
 *
 * A value has its own stamp. The head maps each key to a stamp and the pack
 * that holds its frame, 0 while the slot is Hot. A cut writes the Hot frames
 * and the live frames of the packs it compacts into one new pack, then lists a
 * new set of packs. A Snapshot keeps the locations it was captured with, and
 * takes the pin's root along as its tail base. Its lease names the generation
 * current at the capture.
 *
 * Clock is FALSE for a Directory, whose lease lasts until the last share drops.
 * It is TRUE for objects@1 and sim@1, where a lease also ends by time or when a
 * capture would lease more than MaxLeased generations.
 *
 * A read is two steps, the resolution and the arrival of the frame. Not
 * modelled: cuts step by step and crashes (StoreCommitPath: a crash ends every
 * Snapshot), probes and deadlists (StoreRetention), followers, forks and pages.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS Keys, MaxStamp, MaxCut, Snaps, MaxLeased, Clock, Mutant

Mutants == {"none", "reclaim_leased", "primary_only", "first_drop_ends", "lease_before_cut",
            "no_recheck", "evict_silently", "promote_in_place", "promote_expired"}
ASSUME Mutant \in Mutants

Gens == 0..MaxCut
Packs == 1..MaxCut
None == [s |-> 0, at |-> 0]
NoRoot == [k \in Keys |-> None]

VARIABLES
    ns,         \* stamps drawn
    head, pin,  \* roots: key -> [s, at]; s = 0 is no row
    gen,        \* the current generation; a cut writes pack `gen`
    listed,     \* generation -> packs its MANIFEST lists
    frames,     \* pack -> stamps
    files,      \* packs that exist
    snap,       \* [st, g, root, base, shares, live]
    rd,         \* the read: [st, i, slot]
    ev

vars == <<ns, head, pin, gen, listed, frames, files, snap, rd, ev>>

Free == [st |-> "free", g |-> 0, root |-> NoRoot, base |-> NoRoot, shares |-> 0, live |-> FALSE]
NoRead == [st |-> "idle", i |-> 0, slot |-> None]
\* The packs a root reaches, and its stamps.
Reach(r) == {r[k].at : k \in Keys} \ {0}
Stamps(r) == {r[k].s : k \in Keys} \ {0}

Init ==
    /\ ns = 0 /\ head = NoRoot /\ pin = NoRoot /\ gen = 0
    /\ listed = [g \in Gens |-> {}] /\ frames = [p \in Packs |-> {}] /\ files = {}
    /\ snap = [i \in Snaps |-> Free] /\ rd = NoRead /\ ev = "none"

Write(k) ==
    /\ ns < MaxStamp /\ ns' = ns + 1
    /\ head' = [head EXCEPT ![k] = [s |-> ns + 1, at |-> 0]]
    /\ ev' = "none"
    /\ UNCHANGED <<pin, gen, listed, frames, files, snap, rd>>

\* One cut. `victims` are compacted, and `p` is the pin's new root with the
\* frames to copy for it: the present root, or a promoted Snapshot's.
Publish(victims, p, copied, tag) ==
    LET live == Stamps(head) \cup Stamps(p)
        hot == {head[k].s : k \in {j \in Keys : head[j].at = 0}} \ {0}
        moved == (UNION {frames[v] : v \in victims}) \cap live
        new == hot \cup moved \cup copied
        At(slot) == IF slot.s \in new THEN [slot EXCEPT !.at = gen + 1] ELSE slot
    IN /\ gen < MaxCut
       /\ gen' = gen + 1
       /\ frames' = [frames EXCEPT ![gen + 1] = new]
       /\ files' = files \cup (IF new = {} THEN {} ELSE {gen + 1})
       /\ head' = [k \in Keys |-> At(head[k])]
       /\ pin' = [k \in Keys |-> At(p[k])]
       /\ listed' = [listed EXCEPT ![gen + 1] =
                       {q \in (listed[gen] \ victims) \cup {gen + 1} :
                           \E k \in Keys : head'[k].at = q \/ pin'[k].at = q}]
       /\ ev' = tag
       /\ UNCHANGED <<ns, snap, rd>>

Cut == \E v \in SUBSET listed[gen] : Publish(v, pin, {}, "none")

\* A pin of the head takes the head's root; the cut seals its Hot slots.
PinHead == \E v \in SUBSET listed[gen] : Publish(v, head, {}, "none")

Unpin == Stamps(pin) # {} /\ Publish({}, NoRoot, {}, "none")

\* A pin of an older Snapshot finds each stamp in the generation it publishes, and
\* copies the frames that no listed pack holds (§13.5 step 3).
\* Mutant promote_in_place: it keeps the Snapshot's locations.
\* Mutant promote_expired: an expired lease does not refuse it.
Promote(i) ==
    /\ snap[i].st = "held"
    /\ snap[i].live \/ Reach(snap[i].root) = {} \/ Mutant = "promote_expired"
    /\ LET r == snap[i].root
           Holds(s) == {q \in listed[gen] : s \in frames[q]}
           Find(slot) ==
               IF slot.s = 0 \/ Holds(slot.s) = {} \/ Mutant = "promote_in_place" THEN slot
               ELSE [slot EXCEPT !.at = CHOOSE q \in Holds(slot.s) : TRUE]
           lost == {s \in Stamps(r) : Holds(s) = {}}
       IN /\ Stamps(r) # {}
          /\ Publish({}, [k \in Keys |-> Find(r[k])],
                     IF Mutant = "promote_in_place" THEN {}
                     ELSE {s \in lost : \E k \in Keys : r[k].s = s /\ (r[k].at = 0 \/ r[k].at \in files)},
                     IF \E k \in Keys : r[k].s \in lost /\ r[k].at # 0 THEN "copied" ELSE "none")

\* What a Snapshot's lease keeps: every pack of its generation.
\* Mutant primary_only: only the packs its primary root reaches.
Kept(i) ==
    IF snap[i].st = "held" /\ snap[i].live
    THEN IF Mutant = "primary_only" THEN Reach(snap[i].root) ELSE listed[snap[i].g]
    ELSE {}

Remove(p) ==
    /\ p \in files \ listed[gen]
    /\ Mutant = "reclaim_leased" \/ \A i \in Snaps : p \notin Kept(i)
    /\ files' = files \ {p} /\ ev' = "none"
    /\ UNCHANGED <<ns, head, pin, gen, listed, frames, snap, rd>>

\* A capture has two shares, so that one can drop first. Over the bound, the
\* oldest leased generation expires.
\* Mutant evict_silently: its packs lose their protection, its readers are not told.
\* Mutant lease_before_cut: the lease names the generation before the current one.
Capture(i) ==
    /\ snap[i].st = "free" /\ Stamps(head) \cup Stamps(pin) # {}
    /\ LET g == IF Mutant = "lease_before_cut" /\ gen > 0 THEN gen - 1 ELSE gen
           held == {snap[j].g : j \in {x \in Snaps : snap[x].st = "held" /\ snap[x].live}}
           full == Clock /\ g \notin held /\ Cardinality(held) >= MaxLeased
           oldest == CHOOSE m \in held : \A n \in held : m <= n
           out(j) == full /\ snap[j].st = "held" /\ snap[j].live /\ snap[j].g = oldest
       IN /\ snap' = [j \in Snaps |->
                 IF j = i THEN [st |-> "held", g |-> g, root |-> head, base |-> pin, shares |-> 2,
                                live |-> TRUE]
                 ELSE IF out(j) THEN IF Mutant = "evict_silently" THEN [snap[j] EXCEPT !.g = 0]
                                     ELSE [snap[j] EXCEPT !.live = FALSE]
                 ELSE snap[j]]
          /\ ev' = IF full THEN "evicted" ELSE "none"
    /\ UNCHANGED <<ns, head, pin, gen, listed, frames, files, rd>>

\* Mutant first_drop_ends: the first drop ends the protection.
Drop(i) ==
    /\ snap[i].st = "held" /\ rd.i # i
    /\ snap' = [snap EXCEPT ![i] =
           IF snap[i].shares = 1 THEN Free
           ELSE [@ EXCEPT !.shares = 1, !.g = IF Mutant = "first_drop_ends" THEN 0 ELSE @]]
    /\ ev' = "none"
    /\ UNCHANGED <<ns, head, pin, gen, listed, frames, files, rd>>

Expire(i) ==
    /\ Clock /\ snap[i].st = "held" /\ snap[i].live
    /\ snap' = [snap EXCEPT ![i].live = FALSE] /\ ev' = "none"
    /\ UNCHANGED <<ns, head, pin, gen, listed, frames, files, rd>>

\* A read through the primary root or the tail base. A Hot slot answers at once,
\* so only Cold slots matter here.
Resolve(i) ==
    /\ rd.st = "idle" /\ snap[i].st = "held"
    /\ \E slot \in {snap[i].root[k] : k \in Keys} \cup {snap[i].base[k] : k \in Keys} :
          /\ slot.at # 0
          /\ IF snap[i].live THEN rd' = [st |-> "wait", i |-> i, slot |-> slot] /\ ev' = "none"
             ELSE rd' = rd /\ ev' = "reclaimed"
    /\ UNCHANGED <<ns, head, pin, gen, listed, frames, files, snap>>

\* The answer checks the lease again. Mutant no_recheck: it does not.
Arrive ==
    /\ rd.st = "wait"
    /\ LET live == snap[rd.i].live
           there == rd.slot.at \in files /\ rd.slot.s \in frames[rd.slot.at]
       IN ev' = IF ~live /\ Mutant # "no_recheck" THEN "late_reclaimed"
                ELSE IF ~there THEN "corrupt"
                ELSE IF ~live THEN "after_expiry"
                ELSE IF rd.slot.at \in listed[gen] THEN "none" ELSE "old_read"
    /\ rd' = NoRead
    /\ UNCHANGED <<ns, head, pin, gen, listed, frames, files, snap>>

Next ==
    \/ \E k \in Keys : Write(k)
    \/ Cut \/ PinHead \/ Unpin \/ Arrive
    \/ \E p \in Packs : Remove(p)
    \/ \E i \in Snaps : Promote(i) \/ Capture(i) \/ Drop(i) \/ Expire(i) \/ Resolve(i)

Spec == Init /\ [][Next]_vars

Whole(r, at) ==
    \A k \in Keys : r[k].at # 0 => r[k].at \in at /\ r[k].at \in files /\ r[k].s \in frames[r[k].at]

\* While its lease is live, a Snapshot reads every value it was captured with.
HeldReads ==
    \A i \in Snaps : snap[i].st = "held" /\ snap[i].live =>
        Whole(snap[i].root, Packs) /\ Whole(snap[i].base, Packs)
\* A read never blames the store for a removed pack, nor answers after expiry.
ReadTruth == ev \notin {"corrupt", "after_expiry"}
\* The head and the pin live in the packs the current MANIFEST lists.
RootsListed == Whole(head, listed[gen]) /\ Whole(pin, listed[gen])

\* Witnesses, each violated by a run that reaches the case.
NoOldRead == ev # "old_read"
NoReclaimed == ev # "reclaimed"
NoLateReclaimed == ev # "late_reclaimed"
NoEvicted == ev # "evicted"
NoCopied == ev # "copied"
\* A pack that only a Snapshot's tail base still needs.
NoBaseOnly ==
    ~\E i \in Snaps : \E p \in Kept(i) \cap files :
        p \in Reach(snap[i].base) \ (Reach(snap[i].root) \cup listed[gen])
=============================================================================
