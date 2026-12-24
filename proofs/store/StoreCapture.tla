---------------------------- MODULE StoreCapture ----------------------------
(*
 * Bounded model of an online Directory backup's capture (STORE-SPEC §15.1, §15.2;
 * §3.5a E1 to E3): the copy runs file by file while the writer commits and cuts.
 *
 * Every frame has its own number. A pack or segment is the set of frames in it, and
 * the store's state is the set of frames an open would read. A cut starts a segment,
 * moves the head's frames into packs (all of them when it compacts), publishes, then
 * unlinks what the MANIFEST no longer lists.
 *
 * `begin_backup` waits until every acknowledged frame is durable, then takes the
 * MANIFEST, the terminal segment's end and the lease in one writer step. The copy
 * reads packs whole, a middle segment through its successor's `prev_end` and the
 * terminal one through the captured end. It syncs each file and writes `EXPORT`
 * last.
 *
 * A frame that was written but not acknowledged when the writer died can stay in its
 * segment, past the end that recovery gives the successor. A crash of the source
 * ends its copy and lease. A power cut of the target loses what was not synced.
 *
 * Not modelled: Bucket sources, direct packs, forks, sealing (§15.1), a second
 * attempt under the one lease, and damaged bytes.
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxFrame, MaxCut, MaxCrash, Mutant

Mutants == {"none", "unlink_leased", "live_manifest", "terminal_to_eof", "middle_to_eof",
            "lease_before_durable", "stamp_first"}
ASSUME Mutant \in Mutants

VARIABLES
    n,          \* frames drawn
    state,      \* acknowledged frames an open reads
    sent,       \* frames written to the open segment, not acknowledged
    packs,      \* pack id -> frames; ids are cut numbers
    segs,       \* segment id -> [all, upto]: its bytes, and the part before its end
    names,      \* files present: <<"p", i>> and <<"j", i>>
    man,        \* MANIFEST: [packs, first]
    open,       \* the open segment
    cuts, crashes,
    lease,      \* files the copy still needs
    job,        \* the capture: [on, man, term, end, h]
    todo,       \* files still to copy
    img,        \* frames copied and synced
    imgSoft,    \* frames copied, not synced
    stamp,      \* EXPORT is in the target
    missing     \* the copy found no file

vars == <<n, state, sent, packs, segs, names, man, open, cuts, crashes, lease, job, todo, img,
          imgSoft, stamp, missing>>

Ids == 0..(MaxCut + MaxCrash + 1)
NoSeg == [all |-> {}, upto |-> {}]
NoJob == [on |-> FALSE, man |-> [packs |-> {}, first |-> 0], term |-> 0, end |-> {}, h |-> {}]
Listed(m, last) == {<<"p", i>> : i \in m.packs} \cup {<<"j", i>> : i \in m.first..last}

Init ==
    /\ n = 0 /\ state = {} /\ sent = {}
    /\ packs = [i \in Ids |-> {}] /\ segs = [i \in Ids |-> NoSeg]
    /\ names = {<<"j", 0>>} /\ man = [packs |-> {}, first |-> 0] /\ open = 0
    /\ cuts = 0 /\ crashes = 0
    /\ lease = {} /\ job = NoJob /\ todo = {} /\ img = {} /\ imgSoft = {} /\ stamp = FALSE
    /\ missing = FALSE

Copying == <<lease, job, todo, img, imgSoft, stamp, missing>>

-----------------------------------------------------------------------------
\* The writer.

Write ==
    /\ n < MaxFrame /\ n' = n + 1
    /\ sent' = sent \cup {n + 1}
    /\ segs' = [segs EXCEPT ![open].all = @ \cup {n + 1}]
    /\ UNCHANGED <<state, packs, names, man, open, cuts, crashes>> /\ UNCHANGED Copying

Ack ==
    /\ sent # {} /\ sent' = {}
    /\ state' = state \cup sent
    /\ segs' = [segs EXCEPT ![open].upto = @ \cup sent]
    /\ UNCHANGED <<n, packs, names, man, open, cuts, crashes>> /\ UNCHANGED Copying

\* The journal rotates with nothing in flight.
Cut(compact) ==
    LET id == open + 1
        kept == IF compact THEN {} ELSE man.packs
        held == UNION {packs[i] : i \in kept}
    IN /\ cuts < MaxCut /\ sent = {} /\ cuts' = cuts + 1
       /\ packs' = [packs EXCEPT ![id] = state \ held]
       /\ names' = names \cup {<<"p", id>>, <<"j", id>>}
       /\ man' = [packs |-> kept \cup {id}, first |-> id]
       /\ open' = id
       /\ UNCHANGED <<n, state, sent, segs, crashes>> /\ UNCHANGED Copying

Unlink(f) ==
    /\ f \in names \ Listed(man, open)
    /\ f \notin lease \/ Mutant = "unlink_leased"
    /\ names' = names \ {f}
    /\ UNCHANGED <<n, state, sent, packs, segs, man, open, cuts, crashes>> /\ UNCHANGED Copying

\* The next open drops frames past the end and starts a successor.
SourceCrash ==
    /\ crashes < MaxCrash /\ crashes' = crashes + 1
    /\ sent' = {} /\ open' = open + 1
    /\ names' = names \cup {<<"j", open + 1>>}
    /\ lease' = {} /\ todo' = {} /\ imgSoft' = {}
    /\ job' = IF stamp THEN job ELSE NoJob
    /\ img' = IF stamp THEN img ELSE {}
    /\ UNCHANGED <<n, state, packs, segs, man, cuts, stamp, missing>>

-----------------------------------------------------------------------------
\* The capture.

Source == <<n, state, sent, packs, segs, names, man, open, cuts, crashes>>

Begin ==
    /\ ~job.on
    /\ sent = {} \/ Mutant = "lease_before_durable"
    /\ job' = [on |-> TRUE, man |-> man, term |-> open, end |-> segs[open].all,
               h |-> state \cup sent]
    /\ lease' = Listed(man, open) /\ todo' = Listed(man, open)
    /\ stamp' = (Mutant = "stamp_first")
    /\ UNCHANGED <<img, imgSoft, missing>> /\ UNCHANGED Source

Bytes(f) ==
    IF f[1] = "p" THEN packs[f[2]]
    ELSE IF f[2] = job.term
         THEN IF Mutant = "terminal_to_eof" THEN segs[f[2]].all ELSE job.end
         ELSE IF Mutant = "middle_to_eof" THEN segs[f[2]].all ELSE segs[f[2]].upto

CopyFile(f) ==
    /\ job.on /\ f \in todo
    /\ IF f \in names
       THEN imgSoft' = imgSoft \cup Bytes(f) /\ UNCHANGED missing
       ELSE missing' = TRUE /\ UNCHANGED imgSoft
    \* `live_manifest`: the list comes from the MANIFEST as it is now.
    /\ todo' = IF Mutant = "live_manifest"
               THEN (todo \ {f}) \cap ({<<"p", i>> : i \in man.packs} \cup {<<"j", i>> : i \in Ids})
               ELSE todo \ {f}
    /\ UNCHANGED <<lease, job, img, stamp>> /\ UNCHANGED Source

SyncImage ==
    /\ imgSoft # {} /\ img' = img \cup imgSoft /\ imgSoft' = {}
    /\ UNCHANGED <<lease, job, todo, stamp, missing>> /\ UNCHANGED Source

Stamp ==
    /\ job.on /\ ~stamp /\ todo = {} /\ imgSoft = {} /\ ~missing
    /\ stamp' = TRUE /\ lease' = {}
    /\ UNCHANGED <<job, todo, img, imgSoft, missing>> /\ UNCHANGED Source

Next ==
    \/ Write \/ Ack \/ Cut(TRUE) \/ Cut(FALSE) \/ SourceCrash
    \/ \E f \in {"p", "j"} \X Ids : Unlink(f) \/ CopyFile(f)
    \/ Begin \/ SyncImage \/ Stamp

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety.

\* A stamped capture is the store as it was at the lease, whatever ran during the copy.
ImageIsPoint == stamp => img = job.h
\* The copy finds every file it was given.
CaptureReads == ~missing
\* The captured point is one the source still has after any crash.
PointDurable == job.on => job.h \subseteq state

\* Reachability witnesses (violated means reached).
NoCutInCopy   == ~(stamp /\ job.man # man /\ crashes = 0)
NoLateFrame   == ~(stamp /\ job.term = open /\ segs[open].all # job.end)
NoDeadFrames  == ~(stamp /\ \E i \in job.man.first..job.term : segs[i].all # segs[i].upto /\ i < job.term)
NoLeaseKeeps  == ~(\E f \in lease \cap names : f \notin Listed(man, open))
=============================================================================
