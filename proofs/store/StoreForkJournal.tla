-------------------------- MODULE StoreForkJournal --------------------------
(*
 * Bounded model of a live-head fork's journal durability (store-fork.hirsel
 * `fork_live`, STORE-SPEC §1.9, §3.5, §3.6), apart from checkpoint publication.
 *
 * A live-head fork is one writer call. It prepares the head and its id (the
 * holder's next branch id), sends one fork frame to the journal, waits until
 * the journal has synced through that frame (`durable(fork_ticket)`), installs
 * the head and advances the id, then returns success. A crash can land between
 * any two of those steps; when it lands after the sync the caller never learns
 * the outcome (the acknowledgement is lost). On reopen the store loads the last
 * published MANIFEST and replays the journal's durable prefix: every synced
 * frame, and any prefix of the frames written after the last sync that reached
 * the disk. A checkpoint (a cut) is a separate action: it publishes the
 * installed heads in a MANIFEST and retires the journal. `delete_branch` is a
 * cut. A sync is never a publication: a synced fork is in the journal and in no
 * MANIFEST until a cut runs.
 *
 * Mutant names one seeded bug, or "none":
 *   "ack_before_sync"           the call returns success once the frame is sent,
 *                               before the journal has synced through it
 *   "reopen_next_from_manifest" reopen takes the next branch id from the MANIFEST
 *                               alone, so an id a replayed frame holds is reused
 *   "fork_during_stepped_cut"   fork_live runs without finishing an in-flight
 *                               stepped cut, so CutInstall discards its
 *                               LineageFork row and the next cut publishes a
 *                               branch missing from manifest.lineage
 *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Names, MaxId, MaxCrash, Mutant, Track

ASSUME Mutant \in {"none", "ack_before_sync", "reopen_next_from_manifest",
                   "fork_during_stepped_cut"}

Ids == 1..MaxId
Child(n, i) == [name |-> n, id |-> i]
NoCall == [on |-> FALSE, name |-> "", id |-> 0, phase |-> "none", idx |-> 0]
NoCut == [on |-> FALSE, heads |-> {}, next |-> 0, jlen |-> 0]

VARIABLES
    journal,    \* the journal file's fork frames past the published MANIFEST, in order
    synced,     \* frames 1..synced are synced (durable); later ones may be lost
    manifest,   \* the published MANIFEST: its heads, next branch id, and lineage rows
    heads,      \* writer memory: installed child heads
    next,       \* writer memory: the next branch id
    call,       \* writer memory: the fork call in progress
    cut,        \* writer memory: the stepped cut in flight (CutBegin .. CutInstall)
    forked,     \* writer memory: packs.live.pending_forked LineageFork rows not yet in MANIFEST
    open,       \* the store is open (FALSE between a crash and its reopen)
    acked,      \* caller knowledge: children whose fork returned success and that
                \* no acknowledged delete_branch removed (survives crashes)
    lost,       \* caller knowledge: children whose call sent its frame and then
                \* crashed before it returned (the acknowledgement was lost)
    ev,         \* Track only: what the last step did, for the witnesses
    crashes

vars == <<journal, synced, manifest, heads, next, call, cut, forked, open, acked, lost, ev, crashes>>

Range(s) == {s[i] : i \in DOMAIN s}
Prefix(s, k) == SubSeq(s, 1, k)
Names_(S) == {h.name : h \in S}
Ids_(S) == {h.id : h \in S}
Max(S) == IF S = {} THEN 0 ELSE CHOOSE x \in S : \A y \in S : x >= y

\* What a reopen would recover now: the MANIFEST and the synced frames.
DurableHeads == manifest.heads \cup Range(Prefix(journal, synced))

Init ==
    /\ journal = <<>>
    /\ synced = 0
    /\ manifest = [heads |-> {}, next |-> 1, lineage |-> {}]
    /\ heads = {}
    /\ next = 1
    /\ call = NoCall
    /\ cut = NoCut
    /\ forked = {}
    /\ open = TRUE
    /\ acked = {}
    /\ lost = {}
    /\ ev = {}
    /\ crashes = 0

Tag(t) == IF Track THEN {t} ELSE {}

-----------------------------------------------------------------------------
\* The fork call. A name already a head is refused (Exists) with no effect.
\* Guard (store-fork.hirsel): fork_live finishes any in-flight
\* stepped cut before recording the fork (`~cut.on`).

Prepare(n) ==
    /\ open /\ ~call.on
    /\ Mutant = "fork_during_stepped_cut" \/ ~cut.on
    /\ n \notin Names_(heads)
    /\ next \in Ids
    /\ call' = [on |-> TRUE, name |-> n, id |-> next, phase |-> "prepared", idx |-> 0]
    /\ ev' = {}
    /\ UNCHANGED <<journal, synced, manifest, heads, next, cut, forked, open, acked, lost, crashes>>

Send ==
    /\ open /\ call.on /\ call.phase = "prepared"
    /\ journal' = Append(journal, Child(call.name, call.id))
    /\ call' = [call EXCEPT !.phase = "sent", !.idx = Len(journal) + 1]
    /\ ev' = {}
    /\ UNCHANGED <<synced, manifest, heads, next, cut, forked, open, acked, lost, crashes>>

\* The journal worker syncs everything written so far.
Sync ==
    /\ open /\ synced < Len(journal)
    /\ synced' = Len(journal)
    /\ ev' = {}
    /\ UNCHANGED <<journal, manifest, heads, next, call, cut, forked, open, acked, lost, crashes>>

\* `durable(fork_ticket)` returns: the journal has synced through the frame.
Durable ==
    /\ open /\ call.on /\ call.phase = "sent"
    /\ Mutant = "ack_before_sync" \/ synced >= call.idx
    /\ call' = [call EXCEPT !.phase = "synced"]
    /\ ev' = {}
    /\ UNCHANGED <<journal, synced, manifest, heads, next, cut, forked, open, acked, lost, crashes>>

Install ==
    /\ open /\ call.on /\ call.phase = "synced"
    /\ heads' = heads \cup {Child(call.name, call.id)}
    /\ forked' = forked \cup {Child(call.name, call.id)}
    /\ next' = call.id + 1
    /\ call' = [call EXCEPT !.phase = "installed"]
    /\ ev' = {}
    /\ UNCHANGED <<journal, synced, manifest, cut, open, acked, lost, crashes>>

Return ==
    /\ open /\ call.on /\ call.phase = "installed"
    /\ acked' = acked \cup {Child(call.name, call.id)}
    /\ lost' = {h \in lost : h.name # call.name}
    /\ call' = NoCall
    /\ ev' = {}
    /\ UNCHANGED <<journal, synced, manifest, heads, next, cut, forked, open, crashes>>

-----------------------------------------------------------------------------
\* Cuts. An atomic cut (Checkpoint / Delete) publishes the installed heads and
\* retires the journal. A stepped cut (CutBegin .. CutInstall) pins the heads
\* and journal length at Pin, and at Install publishes only the pinned heads,
\* prunes lineage to them, and resets packs.live.pending_forked (`install_pack_cut_with_live`).

Publish(hs) ==
    /\ manifest' = [heads |-> hs, next |-> next,
                    lineage |-> (manifest.lineage \cap hs) \cup (hs \cap forked)]
    /\ forked' = {}
    /\ journal' = <<>>
    /\ synced' = 0

Checkpoint ==
    /\ open /\ ~call.on /\ ~cut.on
    /\ Publish(heads)
    /\ ev' = IF \E h \in heads : h \notin manifest.heads THEN Tag("publishFork") ELSE {}
    /\ UNCHANGED <<heads, next, call, cut, open, acked, lost, crashes>>

CutBegin ==
    /\ open /\ ~call.on /\ ~cut.on
    /\ cut' = [on |-> TRUE, heads |-> heads, next |-> next, jlen |-> Len(journal)]
    /\ ev' = {}
    /\ UNCHANGED <<journal, synced, manifest, heads, next, call, forked, open, acked, lost, crashes>>

CutInstall ==
    /\ open /\ ~call.on /\ cut.on
    /\ manifest' = [heads |-> cut.heads, next |-> cut.next,
                    lineage |-> (manifest.lineage \cap cut.heads) \cup (cut.heads \cap forked)]
    /\ journal' = SubSeq(journal, cut.jlen + 1, Len(journal))
    /\ synced' = IF synced > cut.jlen THEN synced - cut.jlen ELSE 0
    /\ forked' = {}
    /\ cut' = NoCut
    /\ ev' = IF \E h \in cut.heads : h \notin manifest.heads THEN Tag("publishFork") ELSE {}
    /\ UNCHANGED <<heads, next, call, open, acked, lost, crashes>>

\* `delete_branch` of child n: its own cut, acknowledged when it publishes.
Delete(n) ==
    /\ open /\ ~call.on /\ ~cut.on
    /\ n \in Names_(heads)
    /\ LET gone == {h \in heads : h.name = n}
       IN /\ heads' = heads \ gone
          /\ Publish(heads \ gone)
          /\ acked' = acked \ gone
          /\ lost' = lost \ gone
          /\ ev' = Tag("delete")
    /\ UNCHANGED <<next, call, cut, open, crashes>>

-----------------------------------------------------------------------------
\* Crash: writer memory is gone. Frames past the last sync survive as some
\* prefix of what was written (k). A call that had sent its frame loses its
\* reply: the caller cannot tell whether the fork is durable.

Crash(k) ==
    /\ open /\ crashes < MaxCrash
    /\ k \in synced..Len(journal)
    /\ journal' = Prefix(journal, k)
    /\ synced' = k
    /\ lost' = IF call.on /\ call.phase \in {"sent", "synced", "installed"}
               THEN lost \cup {Child(call.name, call.id)} ELSE lost
    /\ open' = FALSE
    /\ heads' = {}
    /\ call' = NoCall
    /\ cut' = NoCut
    /\ forked' = {}
    /\ crashes' = crashes + 1
    /\ ev' = {}
    /\ UNCHANGED <<manifest, next, acked>>

\* Reopen from the durable prefix: the MANIFEST's heads, then every replayed
\* fork frame; the next id passes every id either holds.
Reopen ==
    /\ ~open
    /\ LET replayed == Range(journal)
           recovered == manifest.heads \cup replayed
       IN /\ heads' = recovered
          /\ forked' = replayed
          /\ next' = IF Mutant = "reopen_next_from_manifest" THEN manifest.next
                     ELSE Max({manifest.next} \cup {h.id + 1 : h \in replayed})
          /\ ev' = (IF \E h \in lost : h \in recovered THEN Tag("lostRecovered") ELSE {})
                   \cup (IF \E h \in replayed : h \in acked THEN Tag("journalRecovered") ELSE {})
    /\ open' = TRUE
    /\ UNCHANGED <<journal, synced, manifest, call, cut, acked, lost, crashes>>

Next ==
    \/ \E n \in Names : Prepare(n) \/ Delete(n)
    \/ Send \/ Sync \/ Durable \/ Install \/ Return
    \/ Checkpoint \/ CutBegin \/ CutInstall
    \/ \E k \in 0..Len(journal) : Crash(k)
    \/ Reopen

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety.

\* Every child head published in MANIFEST has a matching LineageFork row
\* (`validate_lineage_forks`).
LineageComplete == manifest.heads \subseteq manifest.lineage

\* A fork that returned success survives every crash: the open store has it.
AckedSurvives == open => acked \subseteq heads

\* Success is never reported for a frame that is not durable: every acknowledged
\* child is in the MANIFEST or in the journal's synced prefix, and MANIFEST
\* lineage covers every published child head.
AckedDurable == acked \subseteq DurableHeads /\ LineageComplete

\* No two heads share a name or a branch id, and the next id is fresh, also
\* against the frames a reopen would replay.
UniqueHeads ==
    /\ \A a, b \in heads : a # b => a.name # b.name /\ a.id # b.id
    /\ open => \A h \in heads \cup Range(journal) :
                 h.id < next \/ (call.on /\ h = Child(call.name, call.id))

\* Reachability witnesses (violated means reached; Track on).
NoLostAckRecovered == "lostRecovered" \notin ev   \* a fork whose reply was lost comes back
NoJournalRecovered == "journalRecovered" \notin ev \* an acked fork comes back from the journal, no MANIFEST
NoForkPublished    == "publishFork" \notin ev      \* a cut publishes a journaled fork
NoForkDeleted      == "delete" \notin ev           \* delete_branch of a child
\* A reply lost before the frame reached the disk: the fork is gone and the
\* caller's retry of the name is a new fork.
NoLostAckDropped   == ~(open /\ \E h \in lost : h.name \notin Names_(heads))

=============================================================================
