--------------------------- MODULE StoreHeadClaim ---------------------------
(*
 * Bounded model of a standalone Bucket Place's head (STORE-SPEC §12.3): genesis,
 * claim and advance as conditional PUTs whose requests and replies can be lost,
 * delayed or sent twice.
 *
 * The head is one register. Its body is a pair (epoch, holder) and the history
 * it reaches through LINK, written here as the list of its entries. A PUT names
 * the body it replaces, or NoHead. Bodies stand for their own ETags, the worst
 * case: a tag would recur if a body did.
 *
 * A PUT that was sent can land at any later time, also after its sender gave up
 * or died, as long as the head is still the body it names. The sender may see
 * the reply, see nothing and send the same bytes again, or see a 412 and read
 * the head once (the Q5 rule).
 *
 * Each process is one open. It creates the head or claims it, records its CLAIM
 * entry, then advances and answers fresh reads until it is fenced, gives up or
 * dies. A caller that tries again is another process.
 *
 * Not modelled: checkpoints and reclaim (a rebase reaches the same history as a
 * catch-up), attached Places (StoreStreamPark), ORIGIN and ClaimAuth's expected
 * pair, the removal tombstone, and a provider that breaks its conditions.
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Procs, MaxOps, Mutant

Mutants == {"none", "timeout_acks", "resend_new_tag", "claim_skips_catch_up", "keeps_epoch",
            "follows_new_pair", "lost_after_later_epoch", "open_before_claim_entry",
            "fresh_without_get", "attempt_as_holder"}
ASSUME Mutant \in Mutants

NoHead == [ep |-> 0, h |-> 0, log |-> <<>>]
Pair(b) == <<b.ep, b.h>>
Range(s) == {s[i] : i \in DOMAIN s}
IsPrefix(a, b) == Len(a) <= Len(b) /\ a = SubSeq(b, 1, Len(a))
\* Two opens of one attempt share it; their holders are drawn afresh.
Holder(p) == IF Mutant = "attempt_as_holder" THEN 1 ELSE p
\* An entry: op 0 is the CLAIM entry, and 0 at epoch 0 is genesis's base.
Entry(b, p, op) == [ep |-> b.ep, h |-> Holder(p), op |-> op]
Base(p) == [ep |-> 0, h |-> Holder(p), op |-> 0]

VARIABLES
    head,       \* the register
    puts,       \* PUTs that may still land: [by, kind, body, pre]
    landed,     \* PUTs that did
    pc,         \* new, look, wait, witness, serve, end
    out,        \* how an open or its last write ended
    my,         \* the body the process holds as current
    put,        \* its PUT in progress
    again,      \* that PUT was sent more than once
    pair,       \* the pair the claim started from
    ops,        \* operations issued
    acked,      \* entries whose caller got success
    kept,       \* every landed PUT extended the history it replaced
    stale       \* a fresh read missed an acknowledged entry

vars == <<head, puts, landed, pc, out, my, put, again, pair, ops, acked, kept, stale>>

NoPut == [by |-> 0, kind |-> "none", body |-> NoHead, pre |-> NoHead]

Init ==
    /\ head = NoHead /\ puts = {} /\ landed = {}
    /\ pc = [p \in Procs |-> "new"] /\ out = [p \in Procs |-> "none"]
    /\ my = [p \in Procs |-> NoHead] /\ put = [p \in Procs |-> NoPut]
    /\ again = [p \in Procs |-> FALSE] /\ pair = [p \in Procs |-> <<0, 0>>]
    /\ ops = 0 /\ acked = {} /\ kept = TRUE /\ stale = FALSE

\* Send a PUT and wait for its reply.
Send(p, kind, body, pre) ==
    LET r == [by |-> p, kind |-> kind, body |-> body, pre |-> pre]
    IN /\ puts' = puts \cup {r}
       /\ put' = [put EXCEPT ![p] = r]
       /\ again' = [again EXCEPT ![p] = FALSE]
       /\ pc' = [pc EXCEPT ![p] = "wait"]

End(p, how) ==
    /\ pc' = [pc EXCEPT ![p] = "end"]
    /\ out' = [out EXCEPT ![p] = how]

-----------------------------------------------------------------------------
\* The provider. A PUT lands while the head is the body it names.

Land(r) ==
    /\ r \in puts /\ head = r.pre
    /\ head' = r.body
    /\ puts' = puts \ {r}
    /\ landed' = landed \cup {r}
    /\ kept' = (kept /\ IsPrefix(head.log, r.body.log))
    /\ UNCHANGED <<pc, out, my, put, again, pair, ops, acked, stale>>

-----------------------------------------------------------------------------
\* An open.

\* Step 1's GET, and private recovery from what it returned. No head: genesis.
Start(p) ==
    /\ pc[p] = "new"
    /\ IF head = NoHead
       THEN /\ Send(p, "genesis", [ep |-> 1, h |-> Holder(p), log |-> <<Base(p)>>], NoHead)
            /\ UNCHANGED <<my, pair>>
       ELSE /\ my' = [my EXCEPT ![p] = head]
            /\ pair' = [pair EXCEPT ![p] = Pair(head)]
            /\ pc' = [pc EXCEPT ![p] = "look"]
            /\ UNCHANGED <<puts, put, again>>
    /\ UNCHANGED <<head, landed, out, ops, acked, kept, stale>>

\* Step 4's GET. The admitted head: replace it at once. Its pair at another
\* position: catch up and look again. Another pair: Lost.
FinalGet(p) ==
    /\ pc[p] = "look"
    /\ LET next == IF Mutant = "keeps_epoch" THEN head.ep ELSE head.ep + 1
           same == Pair(head) = pair[p]
       IN CASE head = my[p] \/ (same /\ Mutant = "claim_skips_catch_up") ->
                 /\ Send(p, "claim", [ep |-> next, h |-> Holder(p), log |-> my[p].log], head)
                 /\ UNCHANGED <<my, out>>
            [] head # my[p] /\ (same \/ Mutant = "follows_new_pair")
                 /\ ~(same /\ Mutant = "claim_skips_catch_up") ->
                 /\ my' = [my EXCEPT ![p] = head]
                 /\ UNCHANGED <<puts, put, again, pc, out>>
            [] OTHER ->
                 /\ End(p, "Lost")
                 /\ UNCHANGED <<puts, put, again, my>>
    /\ UNCHANGED <<head, landed, pair, ops, acked, kept, stale>>

\* The holder's next head write: its CLAIM entry first, then one group at a time.
Advance(p) ==
    /\ pc[p] = "serve" /\ ops < MaxOps
    /\ ops' = ops + 1
    /\ Send(p, "advance", [my[p] EXCEPT !.log = Append(@, Entry(my[p], p, ops + 1))], my[p])
    /\ UNCHANGED <<head, landed, out, my, pair, acked, kept, stale>>

\* `fresh_snapshot`: one GET between advances. Another pair fences the holder.
FreshRead(p) ==
    /\ pc[p] = "serve"
    /\ IF Pair(head) = Pair(my[p]) \/ Mutant = "fresh_without_get"
       THEN /\ stale' = (stale \/ ~(acked \subseteq Range(my[p].log)))
            /\ UNCHANGED <<pc, out>>
       ELSE /\ End(p, "Fenced") /\ UNCHANGED stale
    /\ UNCHANGED <<head, puts, landed, my, put, again, pair, ops, acked, kept>>

-----------------------------------------------------------------------------
\* The Q5 rule.

\* The write is known to have landed.
Won(p) ==
    LET b == put[p].body
        first == [b EXCEPT !.log = Append(@, Entry(b, p, 0))]
    IN /\ my' = [my EXCEPT ![p] = b]
       /\ IF put[p].kind \in {"genesis", "claim"} /\ Mutant # "open_before_claim_entry"
          THEN /\ Send(p, "first", first, b)
               /\ UNCHANGED <<out, acked>>
          ELSE /\ pc' = [pc EXCEPT ![p] = "serve"]
               /\ out' = [out EXCEPT ![p] = "Open"]
               /\ acked' = acked \cup {b.log[Len(b.log)]}
               /\ UNCHANGED <<puts, put, again>>

Applied(p) ==
    /\ pc[p] = "wait" /\ put[p] \in landed
    /\ Won(p)
    /\ UNCHANGED <<head, landed, pair, ops, kept, stale>>

\* No reply in time: the same bytes and precondition again.
Resend(p) ==
    /\ pc[p] = "wait" /\ ~again[p]
    /\ again' = [again EXCEPT ![p] = TRUE]
    /\ UNCHANGED <<head, puts, landed, pc, out, my, put, pair, ops, acked, kept, stale>>

\* A 412. The first copy can have landed only if this is the reply to a second.
Refused(p) ==
    /\ pc[p] = "wait" /\ head # put[p].pre
    /\ put[p] \in landed => again[p]
    /\ pc' = [pc EXCEPT ![p] = "witness"]
    /\ UNCHANGED <<head, puts, landed, out, my, put, again, pair, ops, acked, kept, stale>>

\* The budget ran out, or the witness GET failed. Nothing more is sent.
GiveUp(p) ==
    /\ pc[p] \in {"wait", "witness"}
    /\ IF Mutant = "timeout_acks" /\ put[p].kind = "advance"
       THEN Won(p)
       ELSE End(p, "Undecided") /\ UNCHANGED <<puts, my, put, again, acked>>
    /\ UNCHANGED <<head, landed, pair, ops, kept, stale>>

\* The GET after a 412. A witness of the claimant's own pair, or of a later
\* epoch, can follow its write, so it is not Lost.
Witness(p) ==
    /\ pc[p] = "witness"
    /\ LET b == put[p].body
           mayHave == Pair(head) = Pair(b) \/ head.ep > b.ep
       IN IF head = b THEN Won(p)
          ELSE /\ acked' = acked
               /\ CASE put[p].kind = "claim" /\ Pair(head) = pair[p] ->
                         /\ my' = [my EXCEPT ![p] = head]
                         /\ pc' = [pc EXCEPT ![p] = "look"]
                         /\ UNCHANGED <<puts, put, again, out>>
                    [] put[p].kind = "claim" /\ Pair(head) # pair[p] ->
                         /\ End(p, IF mayHave /\ Mutant # "lost_after_later_epoch"
                                   THEN "Undecided" ELSE "Lost")
                         /\ UNCHANGED <<puts, my, put, again>>
                    [] put[p].kind = "genesis" ->
                         /\ End(p, "GenesisLost")
                         /\ UNCHANGED <<puts, my, put, again>>
                    [] put[p].kind \in {"first", "advance"} /\ Mutant = "resend_new_tag" ->
                         /\ Send(p, put[p].kind, b, head)
                         /\ UNCHANGED <<my, out>>
                    [] put[p].kind \in {"first", "advance"} /\ Mutant # "resend_new_tag" ->
                         /\ End(p, IF put[p].kind = "first" THEN "Lost" ELSE "Fenced")
                         /\ UNCHANGED <<puts, my, put, again>>
    /\ UNCHANGED <<head, landed, pair, ops, kept, stale>>

\* Its PUTs stay on the network.
Die(p) ==
    /\ pc[p] \notin {"new", "end"}
    /\ End(p, "dead")
    /\ UNCHANGED <<head, puts, landed, my, put, again, pair, ops, acked, kept, stale>>

Next ==
    \/ \E r \in puts : Land(r)
    \/ \E p \in Procs :
         \/ Start(p) \/ FinalGet(p) \/ Advance(p) \/ FreshRead(p)
         \/ Applied(p) \/ Resend(p) \/ Refused(p) \/ GiveUp(p) \/ Witness(p) \/ Die(p)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Safety.

\* An acknowledged entry is in the history of every later head.
AckedInHead == acked \subseteq Range(head.log)
\* No head write drops or reorders an entry of the head it replaces.
HistoryKept == kept
\* One holder writes at one epoch, and epochs never go back.
EpochOwned ==
    /\ \A i, j \in DOMAIN head.log :
         i < j => /\ head.log[i].ep <= head.log[j].ep
                  /\ head.log[i].ep = head.log[j].ep => head.log[i].h = head.log[j].h
    /\ \A p, q \in Procs : p # q /\ pc[p] = "serve" /\ pc[q] = "serve" => my[p].ep # my[q].ep
\* A claim replaces only the holder it set out to replace.
DeposesItsPair == \A r \in landed : r.kind = "claim" => Pair(r.pre) = pair[r.by]
\* `Lost` says another holder has the store. This open's claim never applied, or it did,
\* the open knew it, and a later claim replaced it before the CLAIM entry was acknowledged.
LostIsLost ==
    \A r \in landed : r.kind = "claim" /\ out[r.by] = "Lost" =>
        put[r.by].kind = "first" /\ Pair(head) # Pair(r.body)
\* An open store has its CLAIM entry in the history.
OpenRecorded == \A p \in Procs : pc[p] = "serve" => Entry(my[p], p, 0) \in Range(head.log)
\* A fresh read has every entry acknowledged before its GET.
FreshReads == ~stale

\* Reachability witnesses (violated means reached).
NoLateLand     == ~(\E r \in landed : pc[r.by] = "end" /\ out[r.by] = "Undecided" /\ head = r.body)
NoOwnWitness   == ~(\E p \in Procs : pc[p] = "witness" /\ head = put[p].body)
NoClaimMoved   == ~(\E p \in Procs : pc[p] = "witness" /\ put[p].kind = "claim" /\ Pair(head) = pair[p])
NoFencedKept   == ~(\E p \in Procs : out[p] = "Fenced" /\ put[p].kind = "advance" /\ put[p] \in landed
                     /\ put[p].body.log[Len(put[p].body.log)] \notin acked)
NoGenesisRace  == ~(\E p \in Procs : out[p] = "GenesisLost" /\ put[p] \notin landed)
NoClaimUnsure  == ~(\E p \in Procs : pc[p] = "witness" /\ put[p].kind = "claim" /\ head.ep > put[p].body.ep)
=============================================================================
