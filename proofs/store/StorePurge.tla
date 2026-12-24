----------------------------- MODULE StorePurge -----------------------------
(*
 * Bounded model of Directory reclamation (STORE-SPEC §15.6): what a purge may
 * remove, and what its certificate promises about the bytes left on disk.
 *
 * A row's value is written once, to a journal segment, and lives on in packs. A
 * cut starts a segment, writes one pack with every value a view needs that no
 * kept pack holds, publishes into one MANIFEST slot, mirrors the other, then
 * unlinks what the MANIFEST no longer lists. A purge pass runs cuts that also
 * move the live values out of one partly live pack at a time. When no such pack
 * is left it syncs the directory, reads every file there and gives its answer.
 *
 * Writes can land between any two steps of a cut. A pass whose head moved ends.
 * The stopped command takes the same steps under LOCK, so it is the run here in
 * which nothing else is written.
 *
 * A process death ends leases and the pass. A power cut may also bring back any
 * name whose unlink was not synced, and lose any pack that was not. Recovery
 * mirrors, unlinks and goes on. StoreCommitPath covers torn slots and journal
 * tails, so a publish is one step here and a written row is durable.
 *
 * Not modelled: page levels (a move can leave an ancestor's pack partly live,
 * which another round moves), stale separators, Tiered's deferred frees, the
 * probe allowance, and an inventory that cannot be read.
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxVal, MaxFile, MaxCrash, Mutant

Mutants == {"none", "certify_unsynced", "certify_over_hold", "certify_over_lease",
            "certify_over_replay", "certify_partly_live", "unlink_before_mirror",
            "unlink_leased", "copy_main_only", "publish_before_sync",
            "stopped_unsynced"}
ASSUME Mutant \in Mutants

Vals == 1..MaxVal
Files == 1..MaxFile
None == [pack |-> FALSE, puts |-> {}, dels |-> {}]

VARIABLES
    main,       \* values the head's rows hold
    pin,        \* values a pin's view holds; {} is no pin
    used,       \* values written so far
    file,       \* a file's bytes, by id
    next,       \* the next file id
    names,      \* names in the directory
    soft,       \* packs not synced yet
    gone,       \* unlinked names whose removal is not synced
    slot,       \* the two MANIFEST slots: [gen, packs, first, main, pin]
    pc,         \* idle, copy, sync, publish, mirror, unlink
    cut,        \* the cut in flight: the record it will publish
    pass,       \* a purge pass is running
    moved,      \* the head moved since the pass began
    lease,      \* files a reader holds
    cert,       \* the last answer: none, verified, blocked
    crashes

vars == <<main, pin, used, file, next, names, soft, gone, slot, pc, cut, pass, moved, lease,
          cert, crashes>>

NoCut == [gen |-> 0, packs |-> {}, first |-> 0, main |-> {}, pin |-> {}]

Cur == IF slot[1].gen >= slot[2].gen THEN 1 ELSE 2
Man == slot[Cur]
Segs(s) == {f \in names : ~file[f].pack /\ f >= s.first}
Puts(S) == UNION {file[f].puts : f \in S}
Dels(S) == UNION {file[f].dels : f \in S}
\* The open segment: the last one.
Tail == CHOOSE f \in Segs(Man) : \A g \in Segs(Man) : g <= f
Reach(s) == s.main \cup s.pin
PartlyLive == {p \in Man.packs : ~(file[p].puts \subseteq Reach(Man))}
\* Files the MANIFEST does not list.
Extra == {f \in names : IF file[f].pack THEN f \notin Man.packs ELSE f < Man.first}

Init ==
    LET m == [gen |-> 1, packs |-> {}, first |-> 1, main |-> {}, pin |-> {}]
    IN /\ main = {} /\ pin = {} /\ used = 0
       /\ file = [f \in Files |-> None] /\ next = 2
       /\ names = {1} /\ soft = {} /\ gone = {}
       /\ slot = [i \in {1, 2} |-> m]
       /\ pc = "idle" /\ cut = NoCut
       /\ pass = FALSE /\ moved = FALSE /\ lease = {} /\ cert = "none" /\ crashes = 0

-----------------------------------------------------------------------------
\* The writer.

Wrote ==
    /\ moved' = pass /\ cert' = "none"
    /\ UNCHANGED <<pin, next, names, soft, gone, slot, pc, cut, pass, lease, crashes>>

Put ==
    /\ used < MaxVal
    /\ used' = used + 1 /\ main' = main \cup {used + 1}
    /\ file' = [file EXCEPT ![Tail].puts = @ \cup {used + 1}]
    /\ Wrote

Delete(v) ==
    /\ v \in main
    /\ main' = main \ {v} /\ file' = [file EXCEPT ![Tail].dels = @ \cup {v}]
    /\ UNCHANGED used /\ Wrote

\* A reader leases the files its view needs.
Lease ==
    /\ lease = {} /\ pc = "idle"
    /\ lease' = Man.packs \cup Segs(Man)
    /\ UNCHANGED <<main, pin, used, file, next, names, soft, gone, slot, pc, cut, pass, moved,
                   cert, crashes>>

Release ==
    /\ lease # {} /\ lease' = {}
    /\ UNCHANGED <<main, pin, used, file, next, names, soft, gone, slot, pc, cut, pass, moved,
                   cert, crashes>>

-----------------------------------------------------------------------------
\* A cut. `sel` is the packs it empties, `view` the pin it leaves.

Start(sel, view) ==
    /\ pc = "idle" /\ next + 1 <= MaxFile
    /\ cut' = [gen |-> Man.gen + 1, packs |-> Man.packs \ sel, first |-> next,
               main |-> main, pin |-> view]
    /\ names' = names \cup {next}
    /\ next' = next + 1
    /\ pc' = "copy"
    /\ UNCHANGED <<main, pin, used, file, soft, gone, slot, lease, crashes>>

OrdinaryCut ==
    /\ ~pass /\ Start({}, pin)
    /\ UNCHANGED <<pass, moved, cert>>

\* Taking or dropping a pin is a cut.
PinCut ==
    /\ ~pass /\ Start({}, IF pin = {} THEN main ELSE {})
    /\ cert' = "none"
    /\ UNCHANGED <<pass, moved>>

Copy ==
    /\ pc = "copy"
    /\ LET want == IF Mutant = "copy_main_only" THEN cut.main ELSE Reach(cut)
           need == want \ Puts(cut.packs)
       IN IF need = {}
          THEN UNCHANGED <<file, names, soft, next, cut>>
          ELSE /\ file' = [file EXCEPT ![next] = [pack |-> TRUE, puts |-> need, dels |-> {}]]
               /\ names' = names \cup {next} /\ soft' = soft \cup {next}
               /\ cut' = [cut EXCEPT !.packs = @ \cup {next}]
               /\ next' = next + 1
    /\ pc' = IF Mutant = "publish_before_sync" THEN "publish" ELSE "sync"
    /\ UNCHANGED <<main, pin, used, gone, slot, pass, moved, lease, cert, crashes>>

Sync ==
    /\ pc = "sync" /\ pc' = "publish"
    /\ soft' = {} /\ gone' = {}
    /\ UNCHANGED <<main, pin, used, file, next, names, slot, cut, pass, moved, lease, cert,
                   crashes>>

Publish ==
    /\ pc = "publish"
    /\ slot' = [slot EXCEPT ![3 - Cur] = cut]
    /\ pin' = cut.pin /\ cut' = NoCut
    /\ pc' = IF Mutant = "unlink_before_mirror" THEN "unlink" ELSE "mirror"
    /\ UNCHANGED <<main, used, file, next, names, soft, gone, pass, moved, lease, cert, crashes>>

Mirror ==
    /\ pc = "mirror" /\ pc' = "unlink"
    /\ slot' = [slot EXCEPT ![3 - Cur] = Man]
    /\ UNCHANGED <<main, pin, used, file, next, names, soft, gone, cut, pass, moved, lease, cert,
                   crashes>>

Unlink(f) ==
    /\ pc \in {"unlink", "idle"} /\ f \in Extra
    /\ f \notin lease \/ Mutant = "unlink_leased"
    /\ names' = names \ {f} /\ gone' = gone \cup {f}
    /\ UNCHANGED <<main, pin, used, file, next, soft, slot, pc, cut, pass, moved, lease, cert,
                   crashes>>

Done ==
    /\ pc = "unlink" /\ Extra \subseteq lease
    /\ pc' = "idle"
    /\ UNCHANGED <<main, pin, used, file, next, names, soft, gone, slot, cut, pass, moved, lease,
                   cert, crashes>>

-----------------------------------------------------------------------------
\* The pass.

\* Its first cut folds the journal.
PurgeStart ==
    /\ ~pass
    /\ \/ PartlyLive = {} /\ Start({}, pin)
       \/ \E p \in PartlyLive : Start({p}, pin)
    /\ pass' = TRUE /\ moved' = FALSE /\ cert' = "none"

Answer(a) ==
    /\ pass' = FALSE /\ cert' = a
    /\ UNCHANGED <<main, pin, used, file, next, names, slot, pc, cut, moved, lease, crashes>>

PurgeNext ==
    /\ pass /\ pc = "idle"
    /\ IF moved /\ Mutant # "certify_over_replay" THEN Answer("none") /\ UNCHANGED <<soft, gone>>
       ELSE IF PartlyLive # {} /\ Mutant # "certify_partly_live"
       THEN /\ \E p \in PartlyLive : Start({p}, pin)
            /\ UNCHANGED <<pass, moved, cert>>
       ELSE IF Extra # {} /\ Mutant # "certify_over_lease"
       THEN \* Only a lease keeps a file here, or the removals go on.
            /\ Extra \subseteq lease
            /\ Answer("none") /\ UNCHANGED <<soft, gone>>
       ELSE /\ IF Mutant = "certify_unsynced" THEN UNCHANGED <<soft, gone>>
               ELSE soft' = {} /\ gone' = {}
            /\ Answer(IF pin # {} /\ Mutant # "certify_over_hold" THEN "blocked" ELSE "verified")

\* `stopped_plan`: a purge of a stopped Store that finds nothing left to remove. LOCK rules out
\* a writer, a pass and a cut. `fenced_capture_walk` syncs the directory before the inventory.
StoppedAnswer ==
    /\ ~pass /\ pc = "idle" /\ lease = {}
    /\ PartlyLive = {} /\ Extra = {}
    /\ Puts(Segs(Man)) = {} /\ Dels(Segs(Man)) = {}
    /\ IF Mutant = "stopped_unsynced" THEN UNCHANGED <<soft, gone>>
       ELSE soft' = {} /\ gone' = {}
    /\ Answer(IF pin # {} THEN "blocked" ELSE "verified")

-----------------------------------------------------------------------------
\* Death, or a power cut when `back` or `lost` is not empty. The open recovers.

Crash(back, lost) ==
    /\ crashes < MaxCrash /\ crashes' = crashes + 1
    /\ names' = (names \ lost) \cup back
    /\ gone' = IF back = {} /\ lost = {} THEN gone ELSE {}
    /\ soft' = IF back = {} /\ lost = {} THEN soft ELSE {}
    /\ pc' = "mirror" /\ cut' = NoCut
    /\ pass' = FALSE /\ moved' = FALSE /\ lease' = {}
    /\ UNCHANGED <<main, pin, used, file, next, slot, cert>>

Next ==
    \/ Put \/ (\E v \in Vals : Delete(v)) \/ Lease \/ Release
    \/ OrdinaryCut \/ PinCut \/ Copy \/ Sync \/ Publish \/ Mirror \/ Done
    \/ \E f \in Files : Unlink(f)
    \/ PurgeStart \/ PurgeNext \/ StoppedAnswer
    \/ \E back \in SUBSET gone, lost \in SUBSET soft : Crash(back, lost)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety.

\* Either slot opens the store: its packs are on disk, hold every value its views read, and
\* the journal from its first segment gives the head's rows.
SlotsUsable ==
    \A i \in {1, 2} :
        LET s == slot[i]
        IN /\ s.packs \subseteq names \ soft
           /\ Reach(s) \subseteq Puts(s.packs)
           /\ (s.main \cup Puts(Segs(s))) \ Dels(Segs(s)) = main
\* A reader's files stay until it releases them.
LeaseReadable == lease \subseteq names
\* After `PurgeVerified` the directory holds no value but the current rows', and after a
\* scoped `PurgeBlocked` none but those and the named holds'. A power cut brings none back.
CertHolds ==
    LET disk == Puts(names \cup gone)
    IN /\ cert = "verified" => pin = {} /\ disk \subseteq main
       /\ cert = "blocked" => disk \subseteq main \cup pin

\* Reachability witnesses (violated means reached).
NoVerified     == ~(cert = "verified" /\ used = MaxVal /\ main # {} /\ main # Vals)
NoBlocked      == ~(cert = "blocked" /\ ~(pin \subseteq main))
NoLeaseKeeps   == ~(pass /\ pc = "idle" /\ Extra # {} /\ Extra \subseteq lease)
NoWriteInCut   == ~(pass /\ moved /\ pc = "publish")
NoLateUnlink   == ~(crashes > 0 /\ pc = "unlink" /\ \E f \in Extra : file[f].puts \cap main = {} /\ file[f].puts # {} /\ file[f].pack)
=============================================================================
