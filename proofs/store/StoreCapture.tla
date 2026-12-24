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
 * A Directory's MANIFEST also names a chain of index files: each listed pack has its table in
 * one of them. A cut writes a new one, moves the tables of any older ones into it, and
 * those leave the list. The run starts with one index file, which holds an older table. A
 * Bucket has no such files. Index files are copied first, and copied and removed in id
 * order: a cut can still land before any copy, so the order hides no lost file.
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
 * With Bucket TRUE the source is a Place. A pack is an object, a segment is the run of
 * entry objects between two checkpoints, and a frame is one entry: written by its PUT and
 * acknowledged by the head CAS. An entry whose writer lost the head stays as an object
 * outside the chain. Names carry a digest, so a GET answers the right bytes or NotFound.
 * Two readers copy from it:
 *   writer  the holder's own backup (`object_export_capture`, `run_object_export_copy`,
 *           `advance_object_export`): its lane keeps the listed names and every entry from
 *           `tail_floor` on, until another holder takes the Place, whose cleanup knows
 *           nothing of the lease. A tail round moves the point forward.
 *   place   a restore that reads a serving or retired Place with no lease
 *           (`stage_place_once`): after NotFound it reads the head again and starts over
 *           if that moved.
 *
 * Not modelled: direct packs, forks, sealing (§15.1), a second attempt under the one
 * lease, damaged bytes, and a point older than the head (StoreHorizon).
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxFrame, MaxCut, MaxCrash, Bucket, Mutant

Mutants == {"none", "unlink_leased", "live_manifest", "terminal_to_eof", "middle_to_eof",
            "lease_before_durable", "stamp_first", "list_entries", "skip_missing", "tail_unheld"}
ASSUME Mutant \in Mutants /\ Bucket \in BOOLEAN

VARIABLES
    n,          \* frames drawn
    state,      \* acknowledged frames an open reads
    sent,       \* frames written to the open segment, not acknowledged
    packs,      \* pack id -> frames; ids are cut numbers
    segs,       \* segment id -> [all, upto]: its bytes, and the part before its end
    names,      \* files present: <<"p", i>>, <<"j", i>> and, for an index file, <<"x", i>>
    man,        \* MANIFEST: [packs, first, tab, ixs]; tab gives a pack's index file
    open,       \* the open segment
    cuts, crashes,
    lease,      \* files the copy still needs
    job,        \* the capture: [on, man, term, end, h]
    todo,       \* files still to copy
    img,        \* frames copied and synced, and index files as Ix(i)
    imgSoft,    \* frames copied, not synced
    stamp,      \* EXPORT is in the target
    missing,    \* the copy found no file
    kind,       \* who copies: directory, writer or place
    taken,      \* another holder has the Place
    retired,    \* the Place's head is a tombstone
    tails       \* a tail round or a new start was taken

vars == <<n, state, sent, packs, segs, names, man, open, cuts, crashes, lease, job, todo, img,
          imgSoft, stamp, missing, kind, taken, retired, tails>>

Ids == 0..(MaxCut + MaxCrash + 1)
NoSeg == [all |-> {}, upto |-> {}]
NoTab == [i \in Ids |-> 0]
Ix(i) == MaxFrame + 1 + i
\* The cut with id i writes index file i; 0 is there from the start. tab[0] is the older table.
NoMan == [packs |-> {}, first |-> 0, tab |-> NoTab, ixs |-> {}]
NoJob == [on |-> FALSE, man |-> NoMan, term |-> 0, end |-> {}, h |-> {}]
Listed(m, last) == {<<"p", i>> : i \in m.packs} \cup {<<"j", i>> : i \in m.first..last}
                   \cup {<<"x", i>> : i \in m.ixs}

Init ==
    /\ n = 0 /\ state = {} /\ sent = {}
    /\ packs = [i \in Ids |-> {}] /\ segs = [i \in Ids |-> NoSeg]
    /\ man = IF Bucket THEN NoMan ELSE [NoMan EXCEPT !.ixs = {0}]
    /\ names = Listed(man, 0) /\ open = 0
    /\ cuts = 0 /\ crashes = 0
    /\ lease = {} /\ job = NoJob /\ todo = {} /\ img = {} /\ imgSoft = {} /\ stamp = FALSE
    /\ missing = FALSE /\ kind = "directory" /\ taken = FALSE /\ retired = FALSE /\ tails = 0

Copying == <<lease, job, todo, img, imgSoft, stamp, missing, kind, taken, retired, tails>>

-----------------------------------------------------------------------------
\* The writer.

Write ==
    /\ n < MaxFrame /\ n' = n + 1 /\ ~retired
    /\ sent' = sent \cup {n + 1}
    /\ segs' = [segs EXCEPT ![open].all = @ \cup {n + 1}]
    /\ UNCHANGED <<state, packs, names, man, open, cuts, crashes>> /\ UNCHANGED Copying

Ack ==
    /\ sent # {} /\ sent' = {} /\ ~retired
    /\ state' = state \cup sent
    /\ segs' = [segs EXCEPT ![open].upto = @ \cup sent]
    /\ UNCHANGED <<n, packs, names, man, open, cuts, crashes>> /\ UNCHANGED Copying

\* The journal rotates with nothing in flight.
Cut(compact) ==
    LET id == open + 1
        kept == IF compact THEN {} ELSE man.packs
        held == UNION {packs[i] : i \in kept}
    IN /\ cuts < MaxCut /\ sent = {} /\ ~retired /\ cuts' = cuts + 1
       /\ packs' = [packs EXCEPT ![id] = state \ held]
       /\ \E drop \in SUBSET man.ixs :
            LET ixs == IF Bucket THEN {} ELSE {id} \cup (man.ixs \ drop)
                tab == [i \in Ids |-> IF Bucket \/ i \notin kept \cup {0, id} THEN 0
                                      ELSE IF i = id \/ man.tab[i] \in drop THEN id
                                      ELSE man.tab[i]]
            IN /\ man' = [packs |-> kept \cup {id}, first |-> id, tab |-> tab, ixs |-> ixs]
               /\ names' = names \cup {<<"p", id>>, <<"j", id>>}
                                \cup (IF Bucket THEN {} ELSE {<<"x", id>>})
       /\ open' = id
       /\ UNCHANGED <<n, state, sent, segs, crashes>> /\ UNCHANGED Copying

\* `reclaim_erase`: the entries from `tail_floor` on, which a later tail round reads.
TailHeld(f) ==
    /\ kind = "writer" /\ ~taken /\ ~stamp /\ Mutant # "tail_unheld"
    /\ f[1] = "j" /\ f[2] >= job.term

\* A retired Place's sweep takes every name; a holder's cleanup keeps what its head lists.
Unlink(f) ==
    /\ f \in names /\ (retired \/ f \notin Listed(man, open))
    /\ (f \notin lease /\ ~TailHeld(f)) \/ Mutant = "unlink_leased"
    /\ f[1] = "x" => \A i \in 0..(f[2] - 1) :
         <<"x", i>> \in names => <<"x", i>> \in Listed(man, open) \cup lease
    /\ names' = names \ {f}
    /\ UNCHANGED <<n, state, sent, packs, segs, man, open, cuts, crashes>> /\ UNCHANGED Copying

\* The next open drops frames past the end and starts a successor.
SourceCrash ==
    /\ ~Bucket /\ crashes < MaxCrash /\ crashes' = crashes + 1
    /\ sent' = {} /\ open' = open + 1
    /\ names' = names \cup {<<"j", open + 1>>}
    /\ lease' = {} /\ todo' = {} /\ imgSoft' = {}
    /\ job' = IF stamp THEN job ELSE NoJob
    /\ img' = IF stamp THEN img ELSE {}
    /\ UNCHANGED <<n, state, packs, segs, man, cuts, stamp, missing, kind, taken, retired, tails>>

\* Another holder claims the Place (StoreHeadClaim) while the earlier one's copy runs on. An
\* entry that never got into the head stays in its segment.
Takeover ==
    /\ Bucket /\ ~retired /\ crashes < MaxCrash /\ crashes' = crashes + 1
    /\ sent' = {} /\ open' = open + 1
    /\ names' = names \cup {<<"j", open + 1>>}
    /\ lease' = {} /\ taken' = TRUE
    /\ UNCHANGED <<n, state, packs, segs, man, cuts, job, todo, img, imgSoft, stamp, missing,
                   kind, retired, tails>>

\* The tombstone replaces the head (StoreErase).
Retire ==
    /\ Bucket /\ ~retired /\ retired' = TRUE
    /\ sent' = {} /\ lease' = {} /\ taken' = TRUE
    /\ UNCHANGED <<n, state, packs, segs, names, man, open, cuts, crashes, job, todo, img,
                   imgSoft, stamp, missing, kind, tails>>

-----------------------------------------------------------------------------
\* The capture.

Source == <<n, state, sent, packs, segs, names, man, open, cuts, crashes>>

Begin ==
    /\ ~Bucket /\ ~job.on
    /\ sent = {} \/ Mutant = "lease_before_durable"
    /\ job' = [on |-> TRUE, man |-> man, term |-> open, end |-> segs[open].all,
               h |-> state \cup sent]
    /\ lease' = Listed(man, open) /\ todo' = Listed(man, open)
    /\ stamp' = (Mutant = "stamp_first")
    /\ UNCHANGED <<img, imgSoft, missing, kind, taken, retired, tails>> /\ UNCHANGED Source

\* One head gives the point, its packs and its chain. The holder's lane is paused meanwhile.
\* A retired Place gives them through the receipt (StoreHorizon `RestoreExact`).
BeginBucket(k) ==
    /\ Bucket /\ ~job.on /\ (k = "writer" => ~taken)
    /\ kind' = k
    /\ job' = [on |-> TRUE, man |-> man, term |-> man.first, end |-> {},
               h |-> IF Mutant = "lease_before_durable" THEN state \cup sent ELSE state]
    /\ todo' = Listed(man, open)
    /\ lease' = IF k = "writer" THEN Listed(man, open) ELSE lease
    /\ UNCHANGED <<img, imgSoft, stamp, missing, taken, retired, tails>> /\ UNCHANGED Source

\* `advance_object_export`: the entries since the first round, and a new point.
Tail ==
    /\ kind = "writer" /\ job.on /\ ~stamp /\ ~taken /\ todo = {} /\ tails = 0
    /\ tails' = 1
    /\ job' = [job EXCEPT !.h = state]
    /\ todo' = {<<"j", i>> : i \in job.term..open}
    /\ UNCHANGED <<lease, img, imgSoft, stamp, missing, kind, taken, retired>>
    /\ UNCHANGED Source

\* `restore_stage_serving_place`: NotFound, the head moved, and the staging is cleared.
Replan ==
    /\ kind = "place" /\ missing /\ ~stamp /\ ~retired /\ Mutant # "skip_missing"
    /\ job' = [on |-> TRUE, man |-> man, term |-> man.first, end |-> {}, h |-> state]
    /\ todo' = Listed(man, open) /\ missing' = FALSE
    /\ img' = {} /\ imgSoft' = {}
    /\ tails' = 1
    /\ UNCHANGED <<lease, stamp, kind, taken, retired>> /\ UNCHANGED Source

Bytes(f) ==
    IF f[1] = "p" THEN packs[f[2]]
    ELSE IF f[1] = "x" THEN {Ix(f[2])}
    ELSE IF Bucket
         THEN IF Mutant = "list_entries" THEN segs[f[2]].all ELSE segs[f[2]].upto \cap job.h
    ELSE IF f[2] = job.term
         THEN IF Mutant = "terminal_to_eof" THEN segs[f[2]].all ELSE job.end
         ELSE IF Mutant = "middle_to_eof" THEN segs[f[2]].all ELSE segs[f[2]].upto

CopyFile(f) ==
    /\ job.on /\ f \in todo
    /\ \A i \in Ids : <<"x", i>> \in todo => f[1] = "x" /\ f[2] <= i
    /\ IF f \in names
       THEN imgSoft' = imgSoft \cup Bytes(f) /\ UNCHANGED missing
       ELSE missing' = TRUE /\ UNCHANGED imgSoft
    \* `live_manifest`: the list comes from the MANIFEST as it is now.
    /\ todo' = IF Mutant = "live_manifest"
               THEN (todo \ {f}) \cap ({<<"p", i>> : i \in man.packs} \cup {<<"j", i>> : i \in Ids}
                                          \cup {<<"x", i>> : i \in man.ixs})
               ELSE todo \ {f}
    /\ UNCHANGED <<lease, job, img, stamp, kind, taken, retired, tails>> /\ UNCHANGED Source

SyncImage ==
    /\ imgSoft # {} /\ img' = img \cup imgSoft /\ imgSoft' = {}
    /\ UNCHANGED <<lease, job, todo, stamp, missing, kind, taken, retired, tails>> /\ UNCHANGED Source

Stamp ==
    /\ job.on /\ ~stamp /\ todo = {} /\ imgSoft = {}
    /\ ~missing \/ Mutant = "skip_missing"
    /\ stamp' = TRUE /\ lease' = {}
    /\ UNCHANGED <<job, todo, img, imgSoft, missing, kind, taken, retired, tails>> /\ UNCHANGED Source

Next ==
    \/ Write \/ Ack \/ Cut(TRUE) \/ Cut(FALSE) \/ SourceCrash
    \/ \E f \in {"p", "j", "x"} \X Ids : Unlink(f) \/ CopyFile(f)
    \/ Begin \/ SyncImage \/ Stamp
    \/ Takeover \/ Retire \/ Tail \/ Replan \/ \E k \in {"writer", "place"} : BeginBucket(k)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety.

\* The image has the index files the captured MANIFEST lists, and with them every pack's table.
IndexCopied ==
    /\ {i \in Ids : Ix(i) \in img} = job.man.ixs
    /\ ~Bucket => \A p \in job.man.packs \cup {0} : Ix(job.man.tab[p]) \in img
\* A stamped capture is the store as it was at the lease, whatever ran during the copy.
ImageIsPoint == stamp => img \cap (1..MaxFrame) = job.h /\ IndexCopied
\* The copy finds every file it was given.
CaptureReads == missing => (kind = "writer" /\ taken) \/ kind = "place"
\* A read with no lease misses an object only once the head has moved, so NotFound under an
\* unmoved head is damage.
MissingMoved == missing /\ kind = "place" => retired \/ man # job.man
\* The captured point is one the source still has after any crash.
PointDurable == job.on => job.h \subseteq state

\* Reachability witnesses (violated means reached).
NoCutInCopy   == ~(stamp /\ job.man # man /\ crashes = 0)
NoLateFrame   == ~(stamp /\ job.term = open /\ segs[open].all # job.end)
NoDeadFrames  == ~(stamp /\ \E i \in job.man.first..job.term : segs[i].all # segs[i].upto /\ i < job.term)
NoLeaseKeeps  == ~(\E f \in lease \cap names : f \notin Listed(man, open))
NoReplan      == ~(stamp /\ kind = "place" /\ tails = 1)
NoTailPoint   == ~(stamp /\ tails = 1 /\ cuts > 0 /\ man.first > job.term /\ job.h \cap segs[man.first].upto # {})
NoTakenCopy   == ~(stamp /\ kind = "writer" /\ taken /\ ~retired /\ man # job.man)
NoTakenMiss   == ~(missing /\ kind = "writer" /\ ~retired)
NoRetiredCopy == ~(stamp /\ kind = "place" /\ retired /\ man = job.man /\ job.h # {})
NoOrphan      == ~(stamp /\ \E i \in job.man.first..open : segs[i].all # segs[i].upto /\ i < open)
NoIndexLeased == ~(stamp = FALSE /\ \E i \in Ids : <<"x", i>> \in lease /\ i \notin man.ixs
                   /\ <<"x", i>> \in todo /\ cuts = MaxCut)
=============================================================================
