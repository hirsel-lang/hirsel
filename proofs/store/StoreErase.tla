---------------------------- MODULE StoreErase ----------------------------
(*
 * Bounded model of the final erase of a Place retired with a window (STORE-SPEC
 * §12.3 "The end"), which StoreHorizon takes as one step: `finish_place_erase`
 * request by request, run by two callers at once and stopped between any two
 * requests, beside the janitor's `sweep_place_tombstone` and creates that land late.
 *
 * It starts at the installed tombstone, with the receipt stored. A finish reads
 * the head, checks the proof (the receipt and the retired MANIFEST it names, and
 * that the window ended), and records the check in the head: the gate. A later
 * finish that finds the gate needs no proof. It then lists and deletes page by
 * page, starts the listing again after a page with a delete, deletes the receipt
 * and lists once more.
 *
 * Objects are numbers in listing order and a page holds one. A create that was
 * sent twice can land once more after its object was deleted: `Late` is such an
 * object, and so is the receipt.
 *
 * Not modelled: when a window ends (StoreHorizon), the head's other fields, a
 * restore that is still reading, and two finishes with different designations.
 *
 * Mutant names one broken rule, or "none"; mutants.txt gives each one's text.
 *)
EXTENDS Naturals

CONSTANTS Runs, Mutant

Mutants == {"none", "no_gate", "gate_unproved", "janitor_ignores_receipt",
            "janitor_ignores_gate", "first_page_only", "keep_receipt"}
ASSUME Mutant \in Mutants

Late == 1
Man == 2
Pack == 3
Rcpt == 4
Objects == 1..4
First == {Man, Pack, Rcpt}  \* stored when the tombstone was installed

VARIABLES
    ended,   \* the window has ended
    desig,   \* Fleet designated the finish; the janitor entry exists from then on
    gate,    \* the head records a passed check
    names,   \* stored objects
    out,     \* creates still to land
    again,   \* ghost: objects that landed late
    run,     \* finish -> [pc, cur]
    jan,     \* the janitor's sweep: [pc, cur, gate]
    early,   \* ghost: something was deleted before the window ended
    done,    \* ghost: a finish answered that the erase is complete
    crashes  \* ghost: a finish stopped after its first delete

vars == <<ended, desig, gate, names, out, again, run, jan, early, done, crashes>>

Idle == [pc |-> "idle", cur |-> 0]
JIdle == [pc |-> "idle", cur |-> 0, gate |-> FALSE]
Min(S) == CHOOSE m \in S : \A n \in S : m <= n
Delete(o) == names' = names \ {o} /\ early' = (early \/ (o \in names /\ ~ended))

EndWindow == ~ended /\ ended' = TRUE
             /\ UNCHANGED <<desig, gate, names, out, again, run, jan, early, done, crashes>>
\* Fleet may designate too soon by Store's reckoning; Store's own check decides.
Designate == ~desig /\ desig' = TRUE
             /\ UNCHANGED <<ended, gate, names, out, again, run, jan, early, done, crashes>>
Land(o) ==
    /\ o \in out /\ o \notin names
    /\ out' = out \ {o} /\ names' = names \cup {o} /\ again' = again \cup {o}
    /\ UNCHANGED <<ended, desig, gate, run, jan, early, done, crashes>>

(* ---- finish_place_erase ---- *)

Go(f, p, c) == run' = [run EXCEPT ![f] = [pc |-> p, cur |-> c]]

Head(f) ==
    /\ run[f].pc = "idle" /\ desig
    /\ Go(f, IF gate THEN "drain" ELSE "check", 0)
    /\ UNCHANGED <<ended, desig, gate, names, out, again, jan, early, done, crashes>>
Check(f) ==
    /\ run[f].pc = "check"
    /\ Go(f, IF (ended /\ {Man, Rcpt} \subseteq names) \/ Mutant = "gate_unproved"
             THEN (IF Mutant = "no_gate" THEN "drain" ELSE "gate") ELSE "idle", 0)
    /\ UNCHANGED <<ended, desig, gate, names, out, again, jan, early, done, crashes>>
\* If-Match on the head it read: a gate written meanwhile makes it start again.
Gate(f) ==
    /\ run[f].pc = "gate"
    /\ gate' = TRUE /\ Go(f, IF gate THEN "idle" ELSE "drain", 0)
    /\ UNCHANGED <<ended, desig, names, out, again, jan, early, done, crashes>>

\* One page: the next object after the cursor, or the end of the listing.
Page(f, from, keep, next) ==
    /\ run[f].pc = from
    /\ LET rest == {o \in names : o > run[f].cur} IN
       IF rest = {}
       THEN /\ Go(f, next, 0) /\ done' = (done \/ next = "idle")
            /\ UNCHANGED <<names, early>>
       ELSE LET o == Min(rest) IN
            IF o \in keep
            THEN Go(f, from, o) /\ UNCHANGED <<names, early, done>>
            ELSE /\ Delete(o)
                 /\ Go(f, IF Mutant = "first_page_only" THEN next ELSE from, 0)
                 /\ done' = (done \/ (Mutant = "first_page_only" /\ next = "idle"))
    /\ UNCHANGED <<ended, desig, gate, out, again, jan, crashes>>
Receipt(f) ==
    /\ run[f].pc = "receipt"
    /\ IF Mutant = "keep_receipt" THEN UNCHANGED <<names, early>> ELSE Delete(Rcpt)
    /\ Go(f, "last", 0)
    /\ UNCHANGED <<ended, desig, gate, out, again, jan, done, crashes>>
Stop(f) ==
    /\ run[f].pc # "idle"
    /\ crashes' = (crashes \/ ~(First \subseteq names))
    /\ Go(f, "idle", 0)
    /\ UNCHANGED <<ended, desig, gate, names, out, again, jan, early, done>>

(* ---- sweep_place_tombstone ---- *)

May(g) == \/ g /\ Mutant # "janitor_ignores_gate"
          \/ Rcpt \notin names
          \/ Mutant = "janitor_ignores_receipt"
JHead ==
    /\ jan.pc = "idle" /\ desig
    /\ jan' = [pc |-> "receipt", cur |-> 0, gate |-> gate]
    /\ UNCHANGED <<ended, desig, gate, names, out, again, run, early, done, crashes>>
JReceipt ==
    /\ jan.pc = "receipt"
    /\ jan' = IF May(jan.gate) THEN [jan EXCEPT !.pc = "sweep"] ELSE JIdle
    /\ UNCHANGED <<ended, desig, gate, names, out, again, run, early, done, crashes>>
JPage ==
    /\ jan.pc = "sweep"
    /\ IF names = {} THEN jan' = JIdle /\ UNCHANGED <<names, early>>
       ELSE Delete(Min(names)) /\ UNCHANGED jan
    /\ UNCHANGED <<ended, desig, gate, out, again, run, done, crashes>>
JStop ==
    /\ jan.pc # "idle" /\ jan' = JIdle
    /\ UNCHANGED <<ended, desig, gate, names, out, again, run, early, done, crashes>>

Init ==
    /\ ended = FALSE /\ desig = FALSE /\ gate = FALSE
    /\ names = First /\ out = {Late, Rcpt} /\ again = {}
    /\ run = [f \in Runs |-> Idle] /\ jan = JIdle
    /\ early = FALSE /\ done = FALSE /\ crashes = FALSE

Next ==
    \/ EndWindow \/ Designate \/ \E o \in out : Land(o)
    \/ \E f \in Runs :
        \/ Head(f) \/ Check(f) \/ Gate(f) \/ Receipt(f) \/ Stop(f)
        \/ Page(f, "drain", {Rcpt}, "receipt")
        \/ Page(f, "last", IF Mutant = "keep_receipt" THEN {Rcpt} ELSE {}, "idle")
    \/ JHead \/ JReceipt \/ JPage \/ JStop

Spec == Init /\ [][Next]_vars

\* Safety.

\* Nothing is deleted before the window ends, whoever asks.
NothingEarly == ~early
\* A finish that stopped at any point can still be done: its check is recorded, or
\* the proof it needs is still there.
CanFinish == gate \/ {Man, Rcpt} \subseteq names
\* A finish that answers leaves only the head and what landed late.
DoneClean == done => names \subseteq again
\* After it, the janitor is never refused, so what lands late goes too.
JanitorFree == done => May(gate)

\* Witnesses, each violated by a run that reaches the case.
NoStoppedErase == ~(crashes /\ done)
NoLateReceipt == ~(done /\ Rcpt \in again /\ Rcpt \in names)
NoLateObject == ~(done /\ Late \in again /\ Late \in names)
NoSweptReceipt == ~(done /\ Rcpt \in again /\ names = {} /\ out = {})
NoBothErase == ~(jan.pc = "sweep" /\ \E f \in Runs : run[f].pc = "drain" /\ Pack \in names)
NoRefusal == ~(desig /\ ~ended /\ jan.pc = "receipt")
=============================================================================
