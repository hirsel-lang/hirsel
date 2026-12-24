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
 * The checkpoint index holds one table per listed pack, in a chain of index files. A cut
 * writes one new file with the new pack's table. It may also move the tables of older
 * files into it: all of a file's, which then leaves the list, or some of one file's, when
 * its budget ends. The last cut's file can also stay for its directory nodes, for one more
 * cut. A pass's cut has
 * no budget, and empties every file with a table that the new directory does not use.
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
 * probe allowance, index nodes that still name a removed pack, and an inventory that cannot be read.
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
\* An index file's id is its cut's segment id past MaxFile.
Index == (MaxFile + 1)..(2 * MaxFile)
NoTab == [p \in Files |-> 0]
None == [pack |-> FALSE, puts |-> {}, dels |-> {}]

VARIABLES
    main,       \* values the head's rows hold
    pin,        \* values a pin's view holds; {} is no pin
    used,       \* values written so far
    file,       \* a file's bytes, by id
    held,       \* the packs whose tables an index file holds
    next,       \* the next file id
    names,      \* names in the directory
    soft,       \* packs and index files not synced yet
    gone,       \* unlinked names whose removal is not synced
    slot,       \* the two MANIFEST slots: [gen, packs, first, main, pin, tab, ixs];
                \* tab gives a pack's index file, ixs the listed index files
    pc,         \* idle, copy, sync, publish, mirror, unlink
    cut,        \* the cut in flight: the record it will publish
    pass,       \* a purge pass is running
    moved,      \* the head moved since the pass began
    lease,      \* files a reader holds
    cert,       \* the last answer: none, verified, blocked
    crashes

vars == <<main, pin, used, file, held, next, names, soft, gone, slot, pc, cut, pass, moved, lease,
          cert, crashes>>

NoCut == [gen |-> 0, packs |-> {}, first |-> 0, main |-> {}, pin |-> {},
          tab |-> NoTab, ixs |-> {}]

Cur == IF slot[1].gen >= slot[2].gen THEN 1 ELSE 2
Man == slot[Cur]
Segs(s) == {f \in names \cap Files : ~file[f].pack /\ f >= s.first}
Puts(S) == UNION {file[f].puts : f \in S \cap Files}
Dels(S) == UNION {file[f].dels : f \in S}
\* The open segment: the last one.
Tail == CHOOSE f \in Segs(Man) : \A g \in Segs(Man) : g <= f
Reach(s) == s.main \cup s.pin
PartlyLive == {p \in Man.packs : ~(file[p].puts \subseteq Reach(Man))}
\* Files the MANIFEST does not list.
Extra == {f \in names : IF f \in Index THEN f \notin Man.ixs
                        ELSE IF file[f].pack THEN f \notin Man.packs ELSE f < Man.first}
\* Listed index files with a table the directory does not use.
DeadTables == {i \in Man.ixs : \E p \in held[i] : p \notin Man.packs \/ Man.tab[p] # i}
\* What index files hold matters while their names can be there.
Settled(present) == [i \in Index |-> IF i \in present THEN held[i] ELSE {}]

Init ==
    LET m == [NoCut EXCEPT !.gen = 1, !.first = 1]
    IN /\ main = {} /\ pin = {} /\ used = 0
       /\ file = [f \in Files |-> None] /\ next = 2
       /\ held = [i \in Index |-> {}]
       /\ names = {1} /\ soft = {} /\ gone = {}
       /\ slot = [i \in {1, 2} |-> m]
       /\ pc = "idle" /\ cut = NoCut
       /\ pass = FALSE /\ moved = FALSE /\ lease = {} /\ cert = "none" /\ crashes = 0

-----------------------------------------------------------------------------
\* The writer.

Wrote ==
    /\ moved' = pass /\ cert' = "none"
    /\ UNCHANGED <<pin, held, next, names, soft, gone, slot, pc, cut, pass, lease, crashes>>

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
    /\ lease' = Man.packs \cup Man.ixs \cup Segs(Man)
    /\ UNCHANGED <<main, pin, used, file, held, next, names, soft, gone, slot, pc, cut, pass, moved,
                   cert, crashes>>

Release ==
    /\ lease # {} /\ lease' = {}
    /\ UNCHANGED <<main, pin, used, file, held, next, names, soft, gone, slot, pc, cut, pass, moved,
                   cert, crashes>>

-----------------------------------------------------------------------------
\* A cut. `sel` is the packs it empties, `view` the pin it leaves.

Start(sel, view) ==
    /\ pc = "idle" /\ next + 1 <= MaxFile
    /\ cut' = [gen |-> Man.gen + 1, packs |-> Man.packs \ sel, first |-> next,
               main |-> main, pin |-> view, tab |-> NoTab, ixs |-> {}]
    /\ names' = names \cup {next}
    /\ next' = next + 1
    /\ pc' = "copy"
    /\ UNCHANGED <<main, pin, used, file, held, soft, gone, slot, lease, crashes>>

OrdinaryCut ==
    /\ ~pass /\ Start({}, pin)
    /\ UNCHANGED <<pass, moved, cert>>

\* Taking or dropping a pin is a cut.
PinCut ==
    /\ ~pass /\ Start({}, IF pin = {} THEN main ELSE {})
    /\ cert' = "none"
    /\ UNCHANGED <<pass, moved>>

\* The index is written last. `drop` is the older index files it empties; `part` is the tables
\* it moves out of one file that stays.
Copy ==
    /\ pc = "copy"
    /\ LET want == IF Mutant = "copy_main_only" THEN cut.main ELSE Reach(cut)
           need == want \ Puts(cut.packs)
           new == IF need = {} THEN {} ELSE {next}
           id == MaxFile + cut.first
           \* No live table, and not the last cut's file.
           spent == {i \in Man.ixs : i # MaxFile + Man.first /\ \A p \in cut.packs : Man.tab[p] # i}
           dead == {i \in Man.ixs : \E p \in held[i] : p \notin cut.packs \/ Man.tab[p] # i}
       IN /\ file' = IF need = {} THEN file
                     ELSE [file EXCEPT ![next] = [pack |-> TRUE, puts |-> need, dels |-> {}]]
          /\ names' = names \cup new \cup {id} /\ soft' = soft \cup new \cup {id}
          /\ next' = next + Cardinality(new)
          /\ \E drop \in SUBSET Man.ixs :
             \E part \in SUBSET {p \in cut.packs : Man.tab[p] \notin drop} :
               /\ spent \subseteq drop
               /\ pass => dead \subseteq drop /\ part = {}
               /\ \A p, q \in part : Man.tab[p] = Man.tab[q]
               /\ LET here == new \cup part \cup {p \in cut.packs : Man.tab[p] \in drop}
                  IN
                  /\ held' = [held EXCEPT ![id] = here]
                  /\ cut' = [cut EXCEPT !.packs = @ \cup new, !.ixs = {id} \cup (Man.ixs \ drop),
                                        !.tab = [p \in Files |-> IF p \in here THEN id
                                                                 ELSE IF p \in cut.packs THEN Man.tab[p]
                                                                 ELSE 0]]
    /\ pc' = IF Mutant = "publish_before_sync" THEN "publish" ELSE "sync"
    /\ UNCHANGED <<main, pin, used, gone, slot, pass, moved, lease, cert, crashes>>

Sync ==
    /\ pc = "sync" /\ pc' = "publish"
    /\ soft' = {} /\ gone' = {} /\ held' = Settled(names)
    /\ UNCHANGED <<main, pin, used, file, next, names, slot, cut, pass, moved, lease, cert,
                   crashes>>

Publish ==
    /\ pc = "publish"
    /\ slot' = [slot EXCEPT ![3 - Cur] = cut]
    /\ pin' = cut.pin /\ cut' = NoCut
    /\ pc' = IF Mutant = "unlink_before_mirror" THEN "unlink" ELSE "mirror"
    /\ UNCHANGED <<main, used, file, held, next, names, soft, gone, pass, moved, lease, cert, crashes>>

Mirror ==
    /\ pc = "mirror" /\ pc' = "unlink"
    /\ slot' = [slot EXCEPT ![3 - Cur] = Man]
    /\ UNCHANGED <<main, pin, used, file, held, next, names, soft, gone, cut, pass, moved, lease, cert,
                   crashes>>

Unlink(f) ==
    /\ pc \in {"unlink", "idle"} /\ f \in Extra
    /\ f \notin lease \/ Mutant = "unlink_leased"
    \* Index files go first and in id order; one that a lease keeps is passed over.
    /\ \A i \in Extra \cap Index : f \in Files \/ i < f => i \in lease
    /\ names' = names \ {f} /\ gone' = gone \cup {f}
    /\ UNCHANGED <<main, pin, used, file, held, next, soft, slot, pc, cut, pass, moved, lease, cert,
                   crashes>>

Done ==
    /\ pc = "unlink" /\ Extra \subseteq lease
    /\ pc' = "idle"
    /\ UNCHANGED <<main, pin, used, file, held, next, names, soft, gone, slot, cut, pass, moved, lease,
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
    /\ UNCHANGED <<main, pin, used, file, held, next, names, slot, pc, cut, moved, lease, crashes>>

PurgeNext ==
    /\ pass /\ pc = "idle"
    /\ IF moved /\ Mutant # "certify_over_replay" THEN Answer("none") /\ UNCHANGED <<soft, gone>>
       ELSE IF PartlyLive # {} /\ Mutant # "certify_partly_live"
       THEN /\ \E p \in PartlyLive : Start({p}, pin)
            /\ UNCHANGED <<pass, moved, cert>>
       ELSE IF DeadTables # {}
       THEN Start({}, pin) /\ UNCHANGED <<pass, moved, cert>>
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
    /\ PartlyLive = {} /\ DeadTables = {} /\ Extra = {}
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
    /\ held' = IF back = {} /\ lost = {} THEN held ELSE Settled(names')
    /\ UNCHANGED <<main, pin, used, file, next, slot, cert>>

Next ==
    \/ Put \/ (\E v \in Vals : Delete(v)) \/ Lease \/ Release
    \/ OrdinaryCut \/ PinCut \/ Copy \/ Sync \/ Publish \/ Mirror \/ Done
    \/ \E f \in Files \cup Index : Unlink(f)
    \/ PurgeStart \/ PurgeNext \/ StoppedAnswer
    \/ \E back \in SUBSET gone, lost \in SUBSET soft : Crash(back, lost)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety.

\* A slot's index files are on disk and hold a table for each of its packs.
IndexWhole(s) ==
    /\ s.ixs \subseteq names \ soft
    /\ \A p \in s.packs : s.tab[p] \in s.ixs /\ p \in held[s.tab[p]]
\* Either slot opens the store: its packs are on disk, hold every value its views read, and
\* the journal from its first segment gives the head's rows.
SlotsUsable ==
    \A i \in {1, 2} :
        LET s == slot[i]
        IN /\ s.packs \subseteq names \ soft
           /\ IndexWhole(s)
           /\ Reach(s) \subseteq Puts(s.packs)
           /\ (s.main \cup Puts(Segs(s))) \ Dels(Segs(s)) = main
\* A reader's files stay until it releases them.
LeaseReadable == lease \subseteq names
\* After `PurgeVerified` the directory holds no value but the current rows', and after a
\* scoped `PurgeBlocked` none but those and the named holds'. A power cut brings none back.
\* A table counts as its pack's values, and no listed index file holds a removed pack's table.
CertHolds ==
    LET left == names \cup gone
        disk == Puts(left) \cup Puts(UNION {held[i] : i \in left \cap Index})
    IN /\ cert # "none" => \A i \in Man.ixs : held[i] \subseteq Man.packs
       /\ cert = "verified" => pin = {} /\ disk \subseteq main
       /\ cert = "blocked" => disk \subseteq main \cup pin

\* Reachability witnesses (violated means reached).
NoVerified     == ~(cert = "verified" /\ used = MaxVal /\ main # {} /\ main # Vals)
NoBlocked      == ~(cert = "blocked" /\ ~(pin \subseteq main))
NoLeaseKeeps   == ~(pass /\ pc = "idle" /\ Extra # {} /\ Extra \subseteq lease)
NoWriteInCut   == ~(pass /\ moved /\ pc = "publish")
NoLateUnlink   == ~(crashes > 0 /\ pc = "unlink" /\ \E f \in Extra : f \in Files /\ file[f].puts \cap main = {} /\ file[f].puts # {} /\ file[f].pack)
NoChain        == ~(cert = "verified" /\ Cardinality(Man.ixs) > 2)
NoPartMoved    == ~(pc = "idle" /\ \E i \in DeadTables : \E p \in Man.packs : Man.tab[p] = i)
NoDeadTable    == ~(~pass /\ pc = "idle" /\ PartlyLive = {} /\ Extra = {} /\ DeadTables # {}
                    /\ Puts(Segs(Man)) = {} /\ Dels(Segs(Man)) = {})
=============================================================================
