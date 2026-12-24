-------------------------- MODULE StoreSecondStart --------------------------
(*
 * Bounded model of several starts of one attached Place on one host, all on
 * the same stream and incarnation (STORE-SPEC §12.11.4, §12.11.5 "A tail is
 * read at the epoch that wrote it", §12.11.16's second start).
 *
 * The first start is served at epoch 1 when the model begins. Each later start
 * claims the Place while the service may still serve the one before it: it
 * holds the Place in the register, scans the stream for its cutoff, and
 * replaces the head with one that seals the older start's tail and keeps
 * `live` on the same stream. So one stream carries the frames of several
 * epochs, and a create that was outstanding at the scan can land inside the
 * newer start's live range.
 *
 * A batch holds one row for the Place: one epoch and that epoch's frames. A
 * register GET is atomic and follows every create that has landed. Another
 * host's claim, a new incarnation, a settle and the park itself are
 * StoreStreamPark's; the bytes and order of entries are not modelled.
 *)
EXTENDS Naturals, FiniteSets

CONSTANTS MaxFrame, MaxBatch, MaxClaim, MaxCut, Mutant, Track

Epochs == 1..(MaxClaim + 1)
Batches == 1..MaxBatch

VARIABLES
    rev, rows,              \* register: rev and hold rows [tok, ep, st]
    nb, bat,                \* batches issued; each [ep, seen, fr, st]
    head,                   \* [ep, tag, from, sealed, hist]
    sSeen, sRows,           \* the service's last register body
    serve, slot,            \* per epoch: none, on or done; frames not yet in a batch
    nf, acked, fenced, unsure, \* frames issued and how their tickets ended
    shown,                  \* per epoch: the frames that start's state holds
    cl, ncl,                \* the running claim, and claims begun
    ncut, ev

svc == <<sSeen, sRows>>
tix == <<acked, fenced, unsure>>
vars == <<rev, rows, nb, bat, head, svc, serve, slot, nf, tix, shown, cl, ncl, ncut, ev>>

Max(S) == CHOOSE m \in S : \A n \in S : n <= m
Min(S) == CHOOSE m \in S : \A n \in S : m <= n
Note(c, s) == IF Track /\ c THEN ev \cup {s} ELSE ev

Out == {b \in Batches : bat[b].st = "out"}
\* The Place's frames at epoch e in batches f..k whose state is in sts.
\* Mutant live_any_epoch or sealed_any_epoch: that read ignores the row's epoch.
Span(e, f, k, sts, any) ==
    UNION {bat[b].fr : b \in {c \in Batches :
        c >= f /\ c <= k /\ bat[c].st \in sts /\ (any \/ bat[c].ep = e)}}
SealedFrames == UNION {Span(s.ep, s.from, s.k, {"made"}, Mutant = "sealed_any_epoch") : s \in head.sealed}
Live(sts) == Span(head.ep, head.from, MaxBatch, sts, Mutant = "live_any_epoch")

\* What a reader of the head recovers, and what it may yet recover.
Durable == head.hist \cup SealedFrames \cup Live({"made"})
Reach == head.hist \cup SealedFrames \cup Live({"made", "out"})

\* The stream's next seq; an outstanding create keeps its own.
NextSeq == IF Out = {} THEN nb + 1 ELSE Max(Out)

Ended == acked \cup fenced \cup unsure
Landed(e) == Span(e, 1, MaxBatch, {"made"}, FALSE)
Issued(e) == Span(e, 1, MaxBatch, {"made", "out"}, FALSE)
Idle == [st |-> "idle", ep |-> 0, tag |-> 0, from |-> 0, k |-> 0, hrev |-> 0]

Init ==
    /\ rev = 0 /\ rows = {} /\ nb = 0
    /\ bat = [b \in Batches |-> [ep |-> 0, seen |-> 0, fr |-> {}, st |-> "none"]]
    /\ head = [ep |-> 1, tag |-> 1, from |-> 1, sealed |-> {}, hist |-> {}]
    /\ sSeen = 0 /\ sRows = {}
    /\ serve = [e \in Epochs |-> IF e = 1 THEN "on" ELSE "none"]
    /\ slot = [e \in Epochs |-> {}]
    /\ nf = 0 /\ acked = {} /\ fenced = {} /\ unsure = {}
    /\ shown = [e \in Epochs |-> {}]
    /\ cl = Idle /\ ncl = 0 /\ ncut = 0 /\ ev = {}

Commit(e) ==
    /\ serve[e] = "on" /\ nf < MaxFrame
    /\ nf' = nf + 1
    /\ slot' = [slot EXCEPT ![e] = @ \cup {nf + 1}]
    /\ shown' = [shown EXCEPT ![e] = @ \cup {nf + 1}]
    /\ UNCHANGED <<rev, rows, nb, bat, head, svc, serve, tix, cl, ncl, ncut, ev>>

\* One create at a time, with one epoch's frames; a stalled epoch adds nothing.
\* Mutant mixed_slice: the batch takes every waiting slot under the newest epoch.
Batch(e) ==
    /\ Out = {} /\ nb < MaxBatch
    /\ serve[e] = "on" /\ slot[e] # {} /\ ~\E r \in sRows : r.ep = e
    /\ LET all == Mutant = "mixed_slice" /\ e = Max({x \in Epochs : serve[x] = "on"})
           fr == IF all THEN UNION {slot[x] : x \in Epochs} ELSE slot[e]
       IN /\ bat' = [bat EXCEPT ![nb + 1] = [ep |-> e, seen |-> sSeen, fr |-> fr, st |-> "out"]]
          /\ slot' = [x \in Epochs |-> slot[x] \ fr]
    /\ nb' = nb + 1
    /\ UNCHANGED <<rev, rows, head, svc, serve, nf, tix, shown, cl, ncl, ncut, ev>>

Land(b) ==
    /\ bat[b].st = "out"
    /\ bat' = [bat EXCEPT ![b].st = "made"]
    /\ ev' = Note(bat[b].fr \cap fenced # {}, "late")
             \cup Note(bat[b].ep < head.ep /\ b >= head.from, "stray")
    /\ UNCHANGED <<rev, rows, nb, head, svc, serve, slot, nf, tix, shown, cl, ncl, ncut>>

\* Frames a register body with these rows acknowledges.
\* Mutant ack_ignores_hold: a row does not stop an acknowledgement.
Acks(body) ==
    UNION {Landed(e) \ Ended : e \in {x \in Epochs :
        serve[x] = "on" /\ (Mutant = "ack_ignores_hold" \/ ~\E r \in body : r.ep = x)}}

RegGet ==
    /\ sSeen' = rev /\ sRows' = rows
    /\ acked' = acked \cup Acks(rows)
    /\ UNCHANGED <<rev, rows, nb, bat, head, serve, slot, nf, fenced, unsure, shown, cl, ncl, ncut, ev>>

\* Unhold (b): every row the service saw for e is Abandoned.
Unhold(e) ==
    /\ serve[e] = "on"
    /\ LET mine == {r \in sRows : r.ep = e}
       IN /\ mine # {} /\ \A r \in mine : r.st = "Abandoned"
          /\ rows' = rows \ mine
    /\ rev' = rev + 1 /\ sSeen' = rev + 1 /\ sRows' = rows'
    /\ acked' = acked \cup Acks(rows')
    /\ UNCHANGED <<nb, bat, head, serve, slot, nf, fenced, unsure, shown, cl, ncl, ncut, ev>>

\* The service reads a head above e: the sealed entry at e decides its tickets,
\* and with no such entry they end Undecided. The rows for e go (rule c).
\* Mutant first_sealed_entry: the earliest entry on the stream decides them.
\* Mutant missing_entry_fences: with no entry they end Fenced.
Decide(e) ==
    /\ serve[e] = "on" /\ head.ep > e
    /\ LET entry == {s \in head.sealed : s.ep = e}
           used == IF Mutant = "first_sealed_entry" /\ head.sealed # {}
                   THEN {s \in head.sealed : s.ep = Min({t.ep : t \in head.sealed})}
                   ELSE entry
           left == (Issued(e) \cup slot[e]) \ Ended
           ok == (UNION {Span(e, 1, s.k, {"made"}, FALSE) : s \in used}) \cap left
       IN /\ acked' = acked \cup ok
          /\ IF used # {} \/ Mutant = "missing_entry_fences"
             THEN fenced' = fenced \cup (left \ ok) /\ UNCHANGED unsure
             ELSE unsure' = unsure \cup left /\ UNCHANGED fenced
          /\ ev' = Note(ok # {}, "sealed_ack")
                   \cup Note(entry = {} /\ left \cap head.hist # {}, "consumed")
    /\ serve' = [serve EXCEPT ![e] = "done"]
    /\ slot' = [slot EXCEPT ![e] = {}]
    /\ rows' = {r \in rows : r.ep # e} /\ rev' = rev + 1
    /\ sSeen' = rev + 1 /\ sRows' = rows'
    /\ UNCHANGED <<nb, bat, head, nf, shown, cl, ncl, ncut>>

\* The serving start cuts: sealed tails and its landed live tail are folded.
Cut ==
    /\ ncut < MaxCut /\ serve[head.ep] = "on" /\ ~\E r \in sRows : r.ep = head.ep
    /\ head' = [head EXCEPT !.hist = Durable, !.sealed = {}, !.from = NextSeq, !.tag = @ + 1]
    /\ ncut' = ncut + 1
    /\ UNCHANGED <<rev, rows, nb, bat, svc, serve, slot, nf, tix, shown, cl, ncl, ev>>

\* A claim: read the head; hold; scan to the cutoff; replace the head.
CGet ==
    /\ cl.st = "idle" /\ ncl < MaxClaim
    /\ cl' = [Idle EXCEPT !.st = "got", !.ep = head.ep, !.tag = head.tag, !.from = head.from]
    /\ ncl' = ncl + 1
    /\ UNCHANGED <<rev, rows, nb, bat, head, svc, serve, slot, nf, tix, shown, ncut, ev>>

CHold ==
    /\ cl.st = "got"
    /\ rows' = rows \cup {[tok |-> ncl, ep |-> cl.ep, st |-> "Held"]} /\ rev' = rev + 1
    /\ cl' = [cl EXCEPT !.st = "held", !.hrev = rev + 1]
    /\ UNCHANGED <<nb, bat, head, svc, serve, slot, nf, tix, shown, ncl, ncut, ev>>

CScan ==
    /\ cl.st = "held"
    /\ LET good == {m \in Batches : m >= cl.from /\
                      \A n \in cl.from..m : bat[n].st = "made" /\ bat[n].seen < cl.hrev}
       IN cl' = [cl EXCEPT !.st = "scanned", !.k = IF good = {} THEN 0 ELSE Max(good)]
    /\ UNCHANGED <<rev, rows, nb, bat, head, svc, serve, slot, nf, tix, shown, ncl, ncut, ev>>

\* H on the head step 1 read. No empty tail is sealed. A changed head: the claim
\* abandons its row and ends.
CHead ==
    /\ cl.st = "scanned"
    /\ IF head.tag = cl.tag
       THEN LET e == head.ep
                tail == Span(e, head.from, cl.k, {"made"}, Mutant = "live_any_epoch")
                add == IF tail = {} THEN {} ELSE {[ep |-> e, from |-> head.from, k |-> cl.k]}
            IN /\ head' = [head EXCEPT !.ep = e + 1, !.tag = @ + 1, !.from = NextSeq,
                                       !.sealed = @ \cup add]
               /\ shown' = [shown EXCEPT ![e + 1] = head.hist \cup SealedFrames \cup tail]
               /\ serve' = [serve EXCEPT ![e + 1] = "on"]
               /\ ev' = Note(serve[e] = "on", "both_served")
                        \cup Note(add # {} /\ head.sealed # {}, "twice")
               /\ UNCHANGED rows
       ELSE /\ rows' = {IF r.tok = ncl THEN [r EXCEPT !.st = "Abandoned"] ELSE r : r \in rows}
            /\ UNCHANGED <<head, shown, serve, ev>>
    /\ rev' = IF rows' = rows THEN rev ELSE rev + 1
    /\ cl' = Idle
    /\ UNCHANGED <<nb, bat, svc, slot, nf, tix, ncl, ncut>>

Next ==
    \/ \E e \in Epochs : Commit(e) \/ Batch(e) \/ Unhold(e) \/ Decide(e)
    \/ \E b \in Batches : Land(b)
    \/ RegGet \/ Cut \/ CGet \/ CHold \/ CScan \/ CHead

Spec == Init /\ [][Next]_vars

\* An acknowledged frame is in the history every reader recovers.
AckedKept == acked \subseteq Durable
\* A frame reported Fenced never enters the history, whatever still lands.
FencedGone == fenced \cap Reach = {}
\* The newest start's state is exactly the history plus its own waiting frames.
StateIsHistory == serve[head.ep] = "on" => shown[head.ep] = Reach \cup slot[head.ep]

\* Witnesses, each violated by a run that reaches the case.
NoStray == "stray" \notin ev
NoLateLanding == "late" \notin ev
NoBothServed == "both_served" \notin ev
NoTwice == "twice" \notin ev
NoSealedAck == "sealed_ack" \notin ev
NoConsumed == "consumed" \notin ev
=============================================================================
