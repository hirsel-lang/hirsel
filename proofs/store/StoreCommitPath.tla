-------------------------- MODULE StoreCommitPath --------------------------
(*
 * Bounded model of an acknowledged Directory write (STORE-SPEC §3.1-§3.6,
 * §11.12a TEND-5): commits run beside the journal worker and a tended cut,
 * and a crash can land between any two steps, recovery's own steps included.
 *
 * The journal is a chain of segments, each with an END file. The worker writes
 * a group, writes END, then acknowledges; END is synced later. A cut's pin
 * orders a rotation behind the commits it covers and the writer goes on: the
 * worker starts the next segment once those commits are acknowledged, and
 * later commits go there. The two names of that segment may be made ahead of
 * the pin, over empty files, so that the rotation needs no directory sync. The
 * old segment's END and the new one's are synced beside the later commits. The
 * cut's MANIFEST waits for the commits and for both ENDs. It then replaces
 * one slot, syncs the directory, replaces the other slot, syncs again, and
 * only then are the covered segments removed. Between groups the
 * worker may write zeros past the last frame, and a later group lands on them
 * (§3.3a). A zero is no frame, so a reader stops at the first. An open selects the
 * newest valid slot, syncs the directory (O1), reads the segments, completes
 * the mirror, sweeps leftovers and creates its own segment.
 *
 * The checkpoint index is a chain of files. A MANIFEST names a directory, and the
 * directory names the file that holds each table and its own nodes. A cut writes one
 * new file with the root, moves any choice of the older tables into it, and syncs the
 * directory before the first slot. A file the new directory no longer names is
 * removed like a segment, after both slots. The run starts with two files from earlier
 * checkpoints, so the one cut that MaxGen allows is a later link of the chain.
 *
 * Two crashes. A process death keeps every write and name the page cache holds.
 * A power cut keeps what was synced and any subset of the rest: each unsynced
 * name on its own, a prefix of an unsynced group (recovery stops at the first
 * bad frame, so a prefix stands for every subset), and an unsynced END as the
 * old value, the new one or a torn file. Damage makes one settled frame, or
 * one MANIFEST slot, unreadable.
 *
 * Not modelled: when a zero step is due, zeros a staged segment takes before its HEADER
 * (pin_cut_staged_recovers_from_every_power_cut covers them), pack contents, FORK frames, failed host calls
 * (§3.8), readers, a repairing open, and index files emptied in part (StorePurge). The
 * §3.9 executable models and StoreForkJournal cover the first three.
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Integers, Sequences, FiniteSets

CONSTANTS
    MaxCommit,  \* commits issued, over the whole run
    MaxGroup,   \* frames in one group
    EndGroups,  \* END is synced at the latest after this many groups
    MaxSeg,     \* segment numbers
    MaxGen,     \* MANIFEST generations
    RetireAt,   \* an idle recovery that finds this many segments retires them
    MaxCrash,
    CanDamage,  \* one frame or slot may go bad
    Mutant

Mutants == {"none", "ack_before_sync", "end_before_sync", "end_after_ack", "end_never_synced",
            "end_before_header", "publish_live_head", "remove_before_mirror",
            "answer_after_primary", "recovery_skips_o1", "recovery_skips_mirror",
            "recovery_skips_sync", "middle_tail_ok", "keeps_orphan_end",
            "retire_with_frames", "zeros_over_tail", "zeros_beside_group", "end_covers_zeros",
            "publish_before_ack", "publish_before_rotated", "rotate_before_ack",
            "frames_before_rotate", "publish_before_settled", "rotate_onto_unsynced",
            "stages_two_ahead"}
ASSUME Mutant \in Mutants

Bad == -1       \* an unreadable frame, END or slot
NoEnd == -2     \* an END file with no content yet
Segs == 1..MaxSeg

\* hdr: 0 the HEADER is not written, 1 it is durable. prev: the predecessor's
\* valid end. f: the frames in the file (commit ids, or Bad); 1..dur are synced.
\* endc, endd: END in the page cache and on disk, counted in frames.
\* j, e: the names of the segment and of its END: 0 absent, 1 not settled, 2 durable.
\* A removed name goes straight to 0 or stays, since a leftover is harmless.
\* z: 1 when durable zeros follow the frames of the segment the worker writes.
NoSeg == [hdr |-> 0, prev |-> 0, f |-> <<>>, dur |-> 0,
          endc |-> NoEnd, endd |-> NoEnd, j |-> 0, e |-> 0, z |-> 0]

\* idx: the index file with the first old table, with the second, and with the root.
\* Checkpoint generation g writes file g + 1.
OldIdx == <<1, 2, 2>>
Files == 1..(MaxGen + 1)
NoMan == [gen |-> 0, base |-> <<>>, first |-> 1, idx |-> OldIdx]
BadMan == [gen |-> Bad, base |-> <<>>, first |-> 1, idx |-> OldIdx]
Idle == [st |-> "idle", base |-> <<>>, seg |-> 0, idx |-> OldIdx]
NoPub == [step |-> 0, m |-> NoMan, slot |-> 0]

VARIABLES
    seg,        \* the segments on disk
    slot,       \* the two MANIFEST slots: v what a process sees, d what is durable
    files,      \* the names of the index files: 0 absent, 1 not settled, 2 durable
    mode,       \* "open", "down", or a recovery stage
    top,        \* the newest commit id issued
    head,       \* writer memory: every commit of the state it serves, in order
    sent,       \* writer memory: commits of `head` that the worker has taken
    w,          \* the worker: phase, frames in its group, groups since END's sync,
                \* frames before the zeros it is writing (0: no step runs)
    cur,        \* writer memory: the segment the worker writes
    mk,         \* the segment being created: [n, step, owe]; n = 0 for none, step = Ordered
                \* while a pin's rotation waits behind the commits it covers. owe counts the
                \* END syncs the last rotation still owes: the old segment's, then the new one's
    cut,        \* the cut in flight
    pub,        \* the slot publication in flight
    man,        \* writer memory: the installed MANIFEST
    end,        \* recovery memory: valid frames of the last segment
    acked,      \* caller knowledge: the longest prefix a caller holds as durable
    answered,   \* caller knowledge: the newest generation a call returned
    issued,     \* the state served just before the last crash
    fault,      \* what the last recovery got wrong, for the invariants
    power,      \* a power cut since the store was last open
    torn,       \* that power cut tore an END
    crashes,
    damage      \* what went bad: "none", "frame" or "slot"

vars == <<seg, slot, files, mode, top, head, sent, w, cur, mk, cut, pub, man, end, acked,
          answered, issued, fault, power, torn, crashes, damage>>
mem == <<top, head, sent, w, cur, mk, cut, pub, man, end>>
ghost == <<acked, answered, issued, fault, power, torn, crashes, damage>>

IsPrefix(a, b) == Len(a) <= Len(b) /\ a = SubSeq(b, 1, Len(a))
Min(a, b) == IF a < b THEN a ELSE b
Range(s) == {s[i] : i \in DOMAIN s}
\* The number of leading good frames.
Good(f) == IF Bad \in Range(f)
           THEN (CHOOSE i \in DOMAIN f : f[i] = Bad /\ \A k \in 1..(i-1) : f[k] # Bad) - 1
           ELSE Len(f)

Quiet == [ph |-> "idle", k |-> 0, since |-> 0, z |-> 0]

Init ==
    /\ seg = [n \in Segs |-> IF n = 1
                THEN [NoSeg EXCEPT !.hdr = 1, !.endc = 0, !.endd = 0, !.j = 2, !.e = 2]
                ELSE NoSeg]
    /\ slot = [i \in 0..1 |-> [v |-> [NoMan EXCEPT !.gen = 1], d |-> [NoMan EXCEPT !.gen = 1]]]
    /\ files = [f \in Files |-> IF f \in Range(OldIdx) THEN 2 ELSE 0]
    /\ mode = "open" /\ top = 0 /\ head = <<>> /\ sent = 0 /\ w = Quiet /\ cur = 1
    /\ mk = [n |-> 0, step |-> 0, owe |-> 0] /\ cut = Idle /\ pub = NoPub
    /\ man = [NoMan EXCEPT !.gen = 1] /\ end = 0
    /\ acked = <<>> /\ answered = 1 /\ issued = <<>> /\ fault = "none"
    /\ power = FALSE /\ torn = FALSE /\ crashes = 0 /\ damage = "none"

SyncNames(s) == [n \in Segs |-> [s[n] EXCEPT !.j = IF @ = 1 THEN 2 ELSE @,
                                             !.e = IF @ = 1 THEN 2 ELSE @]]
SyncSlots(t) == [i \in 0..1 |-> [v |-> t[i].v, d |-> t[i].v]]
SyncFiles == [f \in Files |-> IF files[f] = 1 THEN 2 ELSE files[f]]

-----------------------------------------------------------------------------
\* The writer and the journal worker.

Ordered == -1
\* The worker creates a segment between groups, so nothing else of its own runs.
Creating == mk.n # 0 /\ mk.step # Ordered
\* A commit issued after the pin is behind the rotation in the worker's queue.
Queued == IF mk.step = Ordered /\ Mutant # "frames_before_rotate" THEN Len(cut.base) ELSE Len(head)

Commit ==
    /\ mode = "open" /\ top < MaxCommit
    /\ top' = top + 1
    /\ head' = Append(head, top + 1)
    /\ UNCHANGED <<seg, slot, files, mode, sent, w, cur, mk, cut, pub, man, end, ghost>>

\* One group's write, submitted and not complete.
Write ==
    /\ mode = "open" /\ ~Creating /\ w.ph = "idle" /\ sent < Queued
    /\ w.since < EndGroups \/ Mutant = "end_never_synced"
    \* The group uses up the zeros, or some are left past it.
    /\ \E k \in 1..Min(MaxGroup, Queued - sent), z \in {0, seg[cur].z} :
        /\ seg' = [seg EXCEPT ![cur].f = @ \o SubSeq(head, sent + 1, sent + k), ![cur].z = z,
                              ![cur].endc = IF Mutant = "end_before_sync"
                                            THEN Len(seg[cur].f) + k ELSE @]
        /\ w' = [w EXCEPT !.ph = "writing", !.k = k]
        /\ sent' = sent + k
    /\ UNCHANGED <<slot, files, mode, top, head, cur, mk, cut, pub, man, end, ghost>>

\* The write completes: its bytes are durable (§3.3b).
Durable ==
    /\ mode = "open" /\ w.ph = "writing"
    /\ seg' = [seg EXCEPT ![cur].dur = Len(seg[cur].f)]
    /\ w' = [w EXCEPT !.ph = "written"]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, cur, mk, cut, pub, man, end, ghost>>

WriteEnd ==
    /\ mode = "open"
    /\ w.ph = (IF Mutant = "end_after_ack" THEN "acked" ELSE "written")
    /\ seg' = [seg EXCEPT ![cur].endc = Len(seg[cur].f)
                                         + (IF Mutant = "end_covers_zeros" THEN seg[cur].z ELSE 0)]
    /\ w' = [w EXCEPT !.ph = IF Mutant = "end_after_ack" THEN "idle" ELSE "ended",
                      !.since = @ + 1]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, cur, mk, cut, pub, man, end, ghost>>

Ack ==
    /\ mode = "open"
    /\ w.ph = (CASE Mutant = "ack_before_sync" -> "writing"
                 [] Mutant = "end_after_ack" -> "written"
                 [] OTHER -> "ended")
    /\ acked' = SubSeq(head, 1, sent)
    \* the early acknowledgement still lets the write finish: the group settles later
    /\ w' = [w EXCEPT !.ph = CASE Mutant = "ack_before_sync" -> "late"
                                [] Mutant = "end_after_ack" -> "acked"
                                [] OTHER -> "idle"]
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, cur, mk, cut, pub, man, end,
                   answered, issued, fault, power, torn, crashes, damage>>

Late ==
    /\ mode = "open" /\ w.ph = "late"
    /\ seg' = [seg EXCEPT ![cur].dur = Len(seg[cur].f), ![cur].endc = Len(seg[cur].f)]
    /\ w' = [w EXCEPT !.ph = "idle", !.since = @ + 1]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, cur, mk, cut, pub, man, end, ghost>>

\* Due at the group limit; the deadline and an empty queue may run it earlier.
SyncEnd ==
    /\ mode = "open" /\ ~Creating /\ w.ph = "idle" /\ w.since > 0 /\ Mutant # "end_never_synced"
    /\ seg' = [seg EXCEPT ![cur].endd = seg[cur].endc]
    /\ w' = [w EXCEPT !.since = 0]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, cur, mk, cut, pub, man, end, ghost>>

\* A zero step, after an acknowledgement. The worker takes no group before it ends.
ZeroStep ==
    /\ mode = "open" /\ ~Creating /\ w.ph = "idle" /\ w.z = 0
    /\ seg[cur].z = 0 /\ Len(seg[cur].f) > 0
    /\ w' = [w EXCEPT !.z = Len(seg[cur].f),
                      !.ph = IF Mutant = "zeros_beside_group" THEN "idle" ELSE "zeroing"]
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, cur, mk, cut, pub, man, end, ghost>>

\* The zeros reach the file from the position the step took when it began.
ZerosLand ==
    /\ mode = "open" /\ w.z # 0 /\ w.ph \in {"idle", "zeroing"}
    /\ LET from == IF Mutant = "zeros_over_tail" THEN w.z ELSE w.z + 1
       IN seg' = [seg EXCEPT ![cur].f = [i \in DOMAIN @ |-> IF i >= from THEN Bad ELSE @[i]],
                             ![cur].z = 1]
    /\ w' = [w EXCEPT !.z = 0, !.ph = "idle"]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, cur, mk, cut, pub, man, end, ghost>>

-----------------------------------------------------------------------------
\* Creating segment mk.n (§3.2 "segment creation"), for a pin and for an open:
\* the file, its HEADER, its END, END's sync, the directory's sync.

Made(n, prev, step) ==
    CASE step = 1 -> [seg EXCEPT ![n] = [NoSeg EXCEPT !.prev = prev, !.j = IF seg[n].j = 2 THEN 2 ELSE 1,
                          !.endc = seg[n].endc, !.endd = seg[n].endd, !.e = seg[n].e]]
      [] step = 2 -> IF Mutant = "end_before_header" THEN seg ELSE [seg EXCEPT ![n].hdr = 1]
      [] step = 3 -> [seg EXCEPT ![n].endc = 0, ![n].endd = NoEnd, ![n].e = IF @ = 2 THEN 2 ELSE 1]
      [] step = 4 -> [seg EXCEPT ![n].endd = 0]
      [] step = 5 -> SyncNames([seg EXCEPT ![n].hdr = 1])

\* The predecessor's valid end that the new HEADER names.
PrevEnd == IF mode = "open" THEN Len(seg[cur].f) ELSE end

Create ==
    /\ mk.n # 0 /\ mk.step \in 0..4
    /\ mode \in {"open", "create"}
    /\ seg' = Made(mk.n, PrevEnd, mk.step + 1)
    /\ slot' = IF mk.step = 4 THEN SyncSlots(slot) ELSE slot
    /\ files' = IF mk.step = 4 THEN SyncFiles ELSE files
    /\ mk' = [mk EXCEPT !.step = @ + 1]
    /\ UNCHANGED <<mode, top, head, sent, w, cur, cut, pub, man, end, ghost>>

-----------------------------------------------------------------------------
\* The tended cut.

\* The pin takes the head's commits and orders the rotation behind them.
Pin ==
    /\ mode = "open" /\ cut.st = "idle" /\ pub.step = 0
    /\ man.gen < MaxGen /\ cur < MaxSeg
    /\ \A n \in Segs : n < man.first => seg[n].j = 0
    /\ cut' = [Idle EXCEPT !.st = "pinned", !.base = head, !.seg = cur + 1]
    /\ mk' = [mk EXCEPT !.n = cur + 1, !.step = Ordered]
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, w, cur, pub, man, end, ghost>>

\* The next segment's two names, made over empty files once END has been synced here,
\* then the directory's sync. Never two segments ahead: recovery takes an empty segment
\* for an unfinished creation only when nothing follows it.
Stage ==
    /\ mode = "open" /\ ~Creating /\ seg[cur].endd > 0
    /\ \E n \in Segs :
        /\ n = cur + 1 \/ (Mutant = "stages_two_ahead" /\ n = cur + 2 /\ seg[cur+1].j = 2)
        /\ seg[n].j = 0
        /\ seg' = [seg EXCEPT ![n] = [NoSeg EXCEPT !.j = 1, !.e = 1]]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, w, cur, mk, cut, pub, man, end, ghost>>

Staging == cur < MaxSeg /\ seg[cur+1].j = 1
SyncStaged ==
    /\ mode = "open" /\ ~Creating /\ Staging
    /\ seg' = SyncNames(seg) /\ slot' = SyncSlots(slot) /\ files' = SyncFiles
    /\ UNCHANGED <<mode, top, head, sent, w, cur, mk, cut, pub, man, end, ghost>>

\* The worker reaches the rotation after every group before it, after the END syncs of
\* the rotation before, and after a staging that has begun.
Rotate ==
    /\ mode = "open" /\ mk.n # 0 /\ mk.step = Ordered /\ mk.owe = 0
    /\ ~Staging \/ Mutant = "rotate_onto_unsynced"
    /\ sent >= Len(cut.base)
    /\ w.ph = "idle" \/ (Mutant = "rotate_before_ack" /\ w.ph = "writing")
    /\ w.z = 0
    /\ seg' = [seg EXCEPT ![cur].z = 0]
    /\ w' = [w EXCEPT !.since = 0]
    /\ mk' = [mk EXCEPT !.step = 0]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, cur, cut, pub, man, end, ghost>>

\* The worker goes on in the new segment. With both names already durable it leaves
\* END's sync and the directory's out.
Rotated ==
    /\ mode = "open" /\ mk.n # 0
    /\ \/ mk.step = 5
       \/ mk.step = 3 /\ (Mutant = "rotate_onto_unsynced" \/ (seg[mk.n].j = 2 /\ seg[mk.n].e = 2))
    /\ cur' = mk.n
    /\ mk' = [n |-> 0, step |-> 0, owe |-> 2]
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, w, cut, pub, man, end, ghost>>

\* Beside the commits: the old segment's END, then the new one's if nothing has synced it.
Settle ==
    /\ mode = "open" /\ mk.owe > 0
    /\ seg' = IF mk.owe = 2 THEN [seg EXCEPT ![cur-1].endd = seg[cur-1].endc]
              ELSE IF seg[cur].endd = NoEnd THEN [seg EXCEPT ![cur].endd = seg[cur].endc]
              ELSE seg
    /\ mk' = [mk EXCEPT !.owe = @ - 1]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, w, cur, cut, pub, man, end, ghost>>

\* The new index file is written and synced under another name, then renamed. `move` is
\* the old tables the cleaner puts into it.
WriteIndex ==
    /\ mode = "open" /\ cut.st = "pinned" /\ pub.step = 0
    /\ LET f == man.gen + 2
       IN /\ files' = [files EXCEPT ![f] = 1]
          /\ \E move \in SUBSET {1, 2} :
               cut' = [cut EXCEPT !.st = "indexed",
                                  !.idx = [i \in 1..3 |-> IF i = 3 \/ i \in move THEN f ELSE man.idx[i]]]
    /\ UNCHANGED <<seg, slot, mode, top, head, sent, w, cur, mk, pub, man, end, ghost>>

\* The covered commits are acknowledged, the segment that follows them is whole, and the
\* END of the segment that holds them is durable.
CutAcked == Len(acked) >= Len(cut.base) \/ Mutant = "publish_before_ack"
CutRotated == \/ mk.n = 0 /\ (mk.owe = 0 \/ Mutant = "publish_before_settled")
              \/ Mutant \in {"publish_before_ack", "publish_before_rotated"}

\* The directory's sync settles the packs and the index file. Commits have run since the pin.
Publish ==
    /\ mode = "open" /\ CutAcked /\ CutRotated /\ cut.st = "indexed" /\ pub.step = 0
    /\ files' = SyncFiles /\ slot' = SyncSlots(slot) /\ seg' = SyncNames(seg)
    /\ pub' = [step |-> 1, slot |-> (man.gen + 1) % 2,
               m |-> [gen |-> man.gen + 1, first |-> cut.seg, idx |-> cut.idx,
                     base |-> IF Mutant = "publish_live_head" THEN head ELSE cut.base]]
    /\ cut' = [cut EXCEPT !.st = "publishing"]
    /\ UNCHANGED <<mode, top, head, sent, w, cur, mk, man, end, ghost>>

\* Steps 1 and 3 rename a synced file onto a slot; 2 and 4 sync the directory.
Slots ==
    /\ pub.step \in 1..4
    /\ LET i == IF pub.step \in 1..2 THEN pub.slot ELSE 1 - pub.slot
       IN IF pub.step \in {1, 3}
          THEN /\ slot' = [slot EXCEPT ![i].v = pub.m]
               /\ seg' = seg /\ files' = files
          ELSE /\ slot' = SyncSlots(slot)
               /\ seg' = SyncNames(seg) /\ files' = SyncFiles
    /\ pub' = [pub EXCEPT !.step = @ + 1]
    /\ answered' = IF Mutant = "answer_after_primary" /\ pub.step = 1 /\ mode = "open"
                   THEN pub.m.gen ELSE answered
    /\ UNCHANGED <<mode, top, head, sent, w, cur, mk, cut, man, end,
                   acked, issued, fault, power, torn, crashes, damage>>

Install ==
    /\ mode = "open" /\ cut.st = "publishing"
    /\ pub.step = (IF Mutant = "remove_before_mirror" THEN 3 ELSE 5)
    /\ man' = pub.m
    /\ answered' = pub.m.gen
    /\ cut' = Idle
    /\ pub' = IF Mutant = "remove_before_mirror" THEN pub ELSE NoPub
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, w, cur, mk, end,
                   acked, issued, fault, power, torn, crashes, damage>>

\* remove_before_mirror: the sibling is replaced after the removals.
LateMirror ==
    /\ Mutant = "remove_before_mirror" /\ mode = "open" /\ cut.st = "idle" /\ pub.step = 5
    /\ pub' = NoPub
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, w, cur, mk, cut, man, end, ghost>>

\* The index files that the installed directory does not name. A cut in flight owns its own.
Unnamed == {f \in Files : files[f] # 0 /\ f < man.idx[3] /\ f \notin Range(man.idx)}
\* They go first, as `queue_removals` puts packs before segments.
RemoveIndex ==
    /\ mode = "open"
    /\ \E f \in Unnamed :
        /\ \A g \in Unnamed : f <= g
        /\ files' = [files EXCEPT ![f] = 0]
    /\ UNCHANGED <<seg, slot, mode, top, head, sent, w, cur, mk, cut, pub, man, end, ghost>>

\* One covered segment and its END, oldest first.
Remove ==
    /\ mode = "open" /\ Unnamed = {}
    /\ \E n \in Segs :
        /\ n < man.first /\ seg[n].j # 0
        /\ \A k \in 1..(n-1) : seg[k].j = 0
        /\ seg' = [seg EXCEPT ![n] = NoSeg]
    /\ UNCHANGED <<slot, files, mode, top, head, sent, w, cur, mk, cut, pub, man, end, ghost>>

-----------------------------------------------------------------------------
\* Recovery, one stage at a time.

Valid(i) == slot[i].v.gen > 0
\* The valid slot with the newest generation.
Pick == IF ~Valid(0) THEN 1
        ELSE IF ~Valid(1) THEN 0
        ELSE IF slot[0].v.gen >= slot[1].v.gen THEN 0 ELSE 1

\* Step 2 with O1. Both slots unreadable is a refusal.
Select ==
    /\ mode = "down"
    /\ IF Valid(0) \/ Valid(1)
       THEN /\ man' = slot[Pick].v /\ mode' = "read" /\ fault' = fault
            /\ IF Mutant = "recovery_skips_o1" THEN UNCHANGED <<slot, files, seg>>
               ELSE slot' = SyncSlots(slot) /\ seg' = SyncNames(seg) /\ files' = SyncFiles
       ELSE /\ man' = man /\ mode' = "refused" /\ fault' = "slots"
            /\ UNCHANGED <<slot, files, seg>>
    /\ UNCHANGED <<top, head, sent, w, cur, mk, cut, pub, end,
                   acked, answered, issued, power, torn, crashes, damage>>

\* Step 5's chain from first_live. A segment is there when its name is and its
\* HEADER is whole. A whole END without a whole HEADER is refused.
There(n) == n \in Segs /\ seg[n].j # 0
Whole(n) == There(n) /\ seg[n].hdr = 1
EndOf(n) == IF seg[n].e # 0 /\ seg[n].endc >= 0 THEN seg[n].endc ELSE NoEnd
Last == CHOOSE n \in Segs \cup {0} :
          /\ \A k \in man.first..n : Whole(k)
          /\ n >= man.first - 1
          /\ ~Whole(n + 1)

\* The frames a segment gives, or Bad for a refusal.
Reads(n) ==
    IF n < Last
    THEN IF Good(seg[n].f) >= seg[n+1].prev THEN seg[n+1].prev
         ELSE IF Mutant = "middle_tail_ok" THEN Good(seg[n].f) ELSE Bad
    ELSE IF EndOf(n) >= 0 /\ Good(seg[n].f) < EndOf(n) THEN Bad ELSE Good(seg[n].f)

RECURSIVE Chain(_)
Chain(n) == IF n < man.first THEN man.base
            ELSE Chain(n - 1) \o SubSeq(seg[n].f, 1, Reads(n))

Refused ==
    \/ Last < man.first
    \/ There(Last + 1) /\ (EndOf(Last + 1) >= 0 \/ There(Last + 2))
    \/ \E n \in man.first..Last : Reads(n) = Bad

\* Steps 5 and 6. Each segment is synced before it is read.
ReadJournal ==
    /\ mode = "read"
    /\ IF Refused
       THEN /\ mode' = "refused" /\ fault' = "journal"
            /\ UNCHANGED <<seg, head, end, cur>>
       ELSE /\ mode' = "retire" /\ fault' = fault
            /\ head' = Chain(Last) /\ end' = Reads(Last) /\ cur' = Last
            /\ seg' = IF Mutant = "recovery_skips_sync" THEN seg
                      ELSE [n \in Segs |-> IF n \in man.first..Last
                                           THEN [seg[n] EXCEPT !.dur = Len(seg[n].f)] ELSE seg[n]]
    /\ UNCHANGED <<slot, files, top, sent, w, mk, cut, pub, man,
                   acked, answered, issued, power, torn, crashes, damage>>

Differ == slot[0].v # slot[1].v

\* Step 2b's mirror barrier, before anything is removed or published. The
\* publication's second half is the same one-slot replacement.
Mirror ==
    /\ mode = "retire" /\ pub.step = 0 /\ Differ /\ Mutant # "recovery_skips_mirror"
    /\ LET good == IF slot[0].v = man THEN 0 ELSE 1
       IN pub' = [step |-> 3, slot |-> good, m |-> man]
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, w, cur, mk, cut, man, end, ghost>>

Settled == ~Differ \/ Mutant = "recovery_skips_mirror"

\* Step 8's idle retirement: several segments and no frame in any of them.
IdleChain == cur - man.first + 1 >= RetireAt /\ (head = man.base \/ Mutant = "retire_with_frames")

Retire ==
    /\ mode = "retire" /\ pub.step = 0 /\ Settled
    /\ IdleChain /\ man.gen < MaxGen /\ cur # man.first
    /\ pub' = [step |-> 1, slot |-> (man.gen + 1) % 2,
               m |-> [man EXCEPT !.gen = @ + 1, !.first = cur]]
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, w, cur, mk, cut, man, end, ghost>>

RecoveryPublished ==
    /\ mode = "retire" /\ pub.step = 5
    /\ man' = pub.m /\ pub' = NoPub
    /\ UNCHANGED <<seg, slot, files, mode, top, head, sent, w, cur, mk, cut, end, ghost>>

\* Leftovers below first_live, and an END left without its segment. The names
\* are settled before the successor is created.
Sweep ==
    /\ mode = "retire" /\ pub.step = 0 /\ Settled
    /\ ~(IdleChain /\ man.gen < MaxGen /\ cur # man.first)
    /\ cur < MaxSeg
    /\ seg' = [n \in Segs |->
                 IF n < man.first THEN NoSeg
                 ELSE IF n > cur /\ Mutant # "keeps_orphan_end"
                      THEN [seg[n] EXCEPT !.e = 0, !.endc = NoEnd, !.endd = NoEnd]
                 ELSE seg[n]]
    /\ files' = [f \in Files |-> IF f \in Range(man.idx) THEN files[f] ELSE 0]
    /\ mode' = "create"
    /\ mk' = [n |-> cur + 1, step |-> 0, owe |-> 0]
    /\ UNCHANGED <<slot, top, head, sent, w, cur, cut, pub, man, end, ghost>>

\* The writer starts. What it serves is now held as durable by whoever reads it.
\* A damaged frame may cost acknowledged commits only as §3.4's residual says:
\* after a power cut, and at most the groups past the synced END unless END tore.
Lost == Len(acked) - Len(head)
Verdict ==
    IF ~IsPrefix(head, issued) THEN "invented"
    ELSE IF man.gen < answered THEN "answer"
    ELSE IF Lost <= 0 THEN "none"
    ELSE IF damage # "frame" THEN "lost"
    ELSE IF ~power THEN "silent"
    ELSE IF ~torn /\ Lost > EndGroups * MaxGroup THEN "unbounded"
    ELSE "none"
Open ==
    /\ mode = "create" /\ mk.step = 5
    /\ mode' = "open" /\ cur' = mk.n /\ mk' = [n |-> 0, step |-> 0, owe |-> 0]
    /\ sent' = Len(head) /\ w' = Quiet
    /\ fault' = IF fault = "none" THEN Verdict ELSE fault
    /\ acked' = head /\ answered' = man.gen /\ issued' = head
    /\ power' = FALSE /\ torn' = FALSE
    /\ UNCHANGED <<seg, slot, files, top, head, cut, pub, man, end, crashes, damage>>

-----------------------------------------------------------------------------
\* Crashes and damage.

Reset ==
    /\ mode' = "down" /\ top' = top /\ head' = <<>> /\ sent' = 0 /\ w' = Quiet /\ cur' = 0
    /\ mk' = [n |-> 0, step |-> 0, owe |-> 0] /\ cut' = Idle /\ pub' = NoPub
    /\ man' = NoMan /\ end' = 0
    /\ issued' = IF mode = "open" THEN head ELSE issued
    /\ crashes' = crashes + 1

Alive == mode \notin {"down", "refused"} /\ crashes < MaxCrash

\* A group still in flight may reach the page cache in part.
Cuttable(n) == IF mode = "open" /\ n = cur /\ w.ph \in {"writing", "late"}
               THEN seg[n].dur..Len(seg[n].f) ELSE {Len(seg[n].f)}

ProcessDeath ==
    /\ Alive /\ Reset
    /\ \E k \in (IF cur \in Segs THEN Cuttable(cur) ELSE {0}) :
         seg' = IF cur \in Segs THEN [seg EXCEPT ![cur].f = SubSeq(@, 1, k), ![cur].z = 0] ELSE seg
    /\ UNCHANGED <<slot, files, acked, answered, fault, power, torn, damage>>

\* Every segment's choices are independent; only an unsynced part has any.
After(n) ==
    LET s == seg[n]
        js == IF s.j = 1 THEN {0, 2} ELSE {s.j}
        es == IF s.e = 1 THEN {0, 2} ELSE {s.e}
        ends == IF s.endc = s.endd THEN {s.endd} ELSE {s.endd, s.endc, Bad}
    IN {[s EXCEPT !.f = SubSeq(s.f, 1, k), !.dur = k, !.j = a, !.e = b,
                       !.endc = x, !.endd = x, !.z = 0] :
          k \in s.dur..Len(s.f), a \in js, b \in es, x \in ends}

RECURSIVE Picks(_)
Picks(n) == IF n = 0 THEN {<<>>} ELSE {Append(p, a) : p \in Picks(n - 1), a \in After(n)}

PowerCut ==
    /\ Alive /\ Reset
    /\ \E pick \in Picks(MaxSeg) :
        /\ seg' = pick
        /\ torn' = (torn \/ \E n \in Segs : pick[n].endc = Bad)
    /\ \E a \in {slot[0].v, slot[0].d}, b \in {slot[1].v, slot[1].d} :
         slot' = [i \in 0..1 |-> IF i = 0 THEN [v |-> a, d |-> a] ELSE [v |-> b, d |-> b]]
    /\ files' \in {g \in [Files -> {0, 2}] : \A f \in Files : files[f] # 1 => g[f] = files[f]}
    /\ power' = TRUE
    /\ UNCHANGED <<acked, answered, fault, damage>>

\* A settled frame or slot goes bad while nothing runs.
DamageFrame ==
    /\ mode = "down" /\ CanDamage /\ damage = "none"
    /\ \E n \in Segs : \E i \in 1..seg[n].dur :
        /\ seg[n].f[i] # Bad
        /\ seg' = [seg EXCEPT ![n].f[i] = Bad]
    /\ damage' = "frame"
    /\ UNCHANGED <<slot, files, mode, mem, acked, answered, issued, fault, power, torn, crashes>>

DamageSlot ==
    /\ mode = "down" /\ CanDamage /\ damage = "none"
    /\ \E i \in 0..1 :
        /\ slot[i].v = slot[i].d
        /\ slot' = [slot EXCEPT ![i] = [v |-> BadMan, d |-> BadMan]]
    /\ damage' = "slot"
    /\ UNCHANGED <<seg, files, mode, mem, acked, answered, issued, fault, power, torn, crashes>>

Next ==
    \/ Commit \/ Write \/ Durable \/ WriteEnd \/ Ack \/ Late \/ SyncEnd
    \/ ZeroStep \/ ZerosLand
    \/ Stage \/ SyncStaged \/ Settle
    \/ Create \/ Pin \/ Rotate \/ Rotated \/ WriteIndex \/ Publish \/ Slots \/ Install \/ LateMirror \/ Remove \/ RemoveIndex
    \/ Select \/ ReadJournal \/ Mirror \/ Retire \/ RecoveryPublished \/ Sweep \/ Open
    \/ ProcessDeath \/ PowerCut \/ DamageFrame \/ DamageSlot

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety. `fault` is judged where recovery ends.

\* An acknowledged commit, or one an earlier open served, is in every later open.
AckedSurvives == fault # "lost"
\* An open serves a prefix of what the crashed writer had committed: no gap, no
\* commit twice, none that was never issued.
PrefixOnly == fault # "invented"
\* A call that returned with a cut's generation finds that generation again.
AnswerSurvives == fault # "answer"
\* Every index file a slot's directory names has a durable name, in the slot a process sees
\* and in the one a power cut leaves; so has every file of the directory the writer serves.
IndexHeld ==
    /\ \A i \in 0..1 : \A m \in {slot[i].v, slot[i].d} :
         m.gen > 0 => \A f \in Range(m.idx) : files[f] = 2
    /\ mode = "open" => \A f \in Range(man.idx) : files[f] = 2
\* No crash refuses an open. Only a damaged frame may.
NoFalseCorrupt == /\ fault # "slots" /\ (fault = "journal" => damage = "frame")
                  /\ IndexHeld
\* AP16 step 4: a cut publishes over acknowledged commits, a covered segment whose END is
\* durable, and a segment already durable.
CutCovered ==
    mode = "open" /\ pub.step > 0 =>
        /\ cut.st = "publishing" =>
             /\ Len(acked) >= Len(cut.base)
             /\ seg[pub.m.first-1].endd = Len(seg[pub.m.first-1].f)
        /\ seg[pub.m.first].hdr = 1 /\ seg[pub.m.first].endd >= 0
        /\ seg[pub.m.first].j = 2 /\ seg[pub.m.first].e = 2
\* §3.4: a process death leaves no acknowledged frame whose damage goes unseen.
DamageRefused == fault # "silent"
\* §3.4: past a whole END, at most end_groups groups are at risk.
LossBounded == fault # "unbounded"

\* Reachability witnesses (violated means reached).
NoGroupOnZeros == ~(mode = "open" /\ w.ph = "written" /\ seg[cur].z = 1)
NoCommitInCut == ~(mode = "open" /\ pub.step = 4 /\ Len(head) > Len(pub.m.base))
NoCommitInRotation == ~(mode = "open" /\ mk.n # 0 /\ Len(head) > Len(cut.base))
NoAckInSettle == ~(mode = "open" /\ mk.n = 0 /\ mk.owe = 2 /\ Len(acked) > Len(cut.base))
NoStagedLeft  == ~(mode = "retire" /\ cur < MaxSeg /\ seg[cur+1].hdr = 0
                   /\ seg[cur+1].j = 2 /\ seg[cur+1].e = 2)
NoSplitSlots  == ~(mode = "retire" /\ pub.step = 3 /\ pub.m.gen > slot[1 - pub.slot].v.gen
                   /\ slot[1 - pub.slot].v.gen > 0)
NoIdleRetire  == ~(mode = "retire" /\ pub.step = 1)
NoOrphanEnd   == ~(mode = "retire" /\ cur < MaxSeg /\ seg[cur+1].j = 0 /\ seg[cur+1].e = 2)
NoLostReply   == ~(mode = "create" /\ mk.step = 5 /\ Len(head) > Len(acked))
NoTornLoss    == ~(mode = "create" /\ mk.step = 5 /\ torn /\ Lost > EndGroups * MaxGroup)
NoIndexOrphan == ~(mode = "retire" /\ \E f \in Files : files[f] # 0 /\ f > man.idx[3])
NoIndexGone   == ~(mode = "open" /\ files[1] = 0 /\ files[2] = 2 /\ man.idx = <<3, 2, 3>>)
=============================================================================
