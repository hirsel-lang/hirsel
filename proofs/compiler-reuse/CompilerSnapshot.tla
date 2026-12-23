-------------------------- MODULE CompilerSnapshot -------------------------
(* One build reads its inputs while somebody edits them. README.md maps each action to the
   compiler. CompilerReuse takes the result as one step.

   Sel is an alias naming A or B. A build has a saved record of the reads its last answer made,
   Sel and then one target, and checks them in the order they were made. A read can find a value,
   find nothing there, or fail.

   Tree says what the build reads. A "capture" never changes. A "stamped" tree changes, and says
   how often each source was written. A "mutable" tree only changes: the build reads each source
   once and answers for those bytes, not for a moment when they were all there. "compared" is a
   mutable tree whose contents are read a second time, which looks like a snapshot and is not. *)
EXTENDS Integers, FiniteSets, TLC

CONSTANTS Fault, Tree, MaxEdits, MaxOutages

Gone == 2
Keys == {"Sel", "A", "B"}
Sources == [Sel: {"A", "B"}, A: {0, Gone}, B: {0, Gone}]

VARIABLES
    src,        \* the live sources
    base,       \* the captured sources, when the tree is a capture
    stamp,      \* how often each was written
    down,       \* the sources that cannot be read just now
    past,       \* every set of sources that was live since this build began
    pins,       \* what this build has read, with the stamp it saw
    saved,      \* the target the last answer read
    checked,    \* the pins looked at again before answering
    record,     \* the contents the evidence says the answer was built from
    pc,
    budget

vars == <<src, base, stamp, down, past, pins, saved, checked, record, pc, budget>>

Empty == [k \in {} |-> 0]
Value(k) == pins[k].val

(* What the program reads next, given what it has read. *)
Wanted(p) ==
    IF "Sel" \notin DOMAIN p THEN {"Sel"} ELSE {p["Sel"].val} \ DOMAIN p

Answer(p) == p[p["Sel"].val].val

Init ==
    /\ src \in Sources
    /\ base = IF Tree = "capture" THEN src ELSE [Sel |-> "A", A |-> 0, B |-> 0]
    /\ stamp = [k \in Keys |-> 0]
    /\ down = {}
    /\ past = {src}
    /\ pins = Empty
    /\ saved \in {"A", "B"}
    /\ checked = {}
    /\ record = Empty
    /\ pc = "read"
    /\ budget = [edits |-> MaxEdits, outages |-> MaxOutages]

Edit ==
    /\ budget.edits > 0
    /\ \E k \in Keys, s \in Sources :
        /\ s[k] /= src[k]
        /\ src' = [src EXCEPT ![k] = s[k]]
        /\ stamp' = [stamp EXCEPT ![k] = @ + 1]
    /\ past' = past \cup {src'}
    /\ budget' = [budget EXCEPT !.edits = @ - 1]
    /\ UNCHANGED <<base, down, pins, saved, checked, pc, record>>

Fail ==
    /\ budget.outages > 0
    /\ \E k \in Keys \ down : down' = down \cup {k}
    /\ budget' = [budget EXCEPT !.outages = @ - 1]
    /\ UNCHANGED <<base, src, stamp, past, pins, saved, checked, pc, record>>

Recover ==
    /\ down /= {}
    /\ down' = {}
    /\ UNCHANGED <<base, src, stamp, past, pins, saved, checked, pc, budget, record>>

Now(k) == IF Tree = "capture" THEN base[k] ELSE src[k]

(* The saved record still speaks for what comes next only while everything before it matched. *)
Premises ==
    IF Fault = "Order" /\ pins = Empty THEN {"Sel", saved} ELSE Wanted(pins)

Read ==
    /\ pc = "read"
    /\ \E k \in Premises \ down :
        LET val == IF Fault = "Membership" /\ k = saved THEN Gone ELSE Now(k)
        IN pins' = (k :> [val |-> val, stamp |-> stamp[k]]) @@ pins
    /\ UNCHANGED <<base, src, stamp, down, past, saved, checked, pc, budget, record>>

(* A failed read says nothing about the input. The build reports it and stops. *)
Refuse ==
    /\ pc = "read"
    /\ \E k \in Premises \cap down :
        IF Fault = "Absent" /\ k /= "Sel"
        THEN /\ pins' = (k :> [val |-> Gone, stamp |-> stamp[k]]) @@ pins
             /\ UNCHANGED pc
        ELSE /\ pc' = "blocked"
             /\ UNCHANGED pins
    /\ UNCHANGED <<base, src, stamp, down, past, saved, checked, budget, record>>

ReadAll ==
    /\ pc = "read"
    /\ Wanted(pins) = {}
    /\ pc' = IF Tree \in {"stamped", "compared"} /\ Fault /= "Unchecked" THEN "check" ELSE "record"
    /\ UNCHANGED <<base, src, stamp, down, past, pins, saved, checked, budget, record>>

Same(k) ==
    IF Tree = "compared" THEN src[k] = pins[k].val ELSE stamp[k] = pins[k].stamp

(* Every pin was read before the first is looked at again, so pins with unchanged stamps were live
   at once. One that moved starts the build over. *)
Again ==
    /\ pc = "check"
    /\ \E k \in DOMAIN pins \ (checked \cup down) :
        IF Same(k)
        THEN /\ checked' = checked \cup {k}
             /\ UNCHANGED <<pins, pc, past>>
        ELSE /\ checked' = {}
             /\ pins' = Empty
             /\ pc' = "read"
             /\ past' = {src}
    /\ UNCHANGED <<base, src, stamp, down, saved, budget, record>>

Unchecked ==
    /\ pc = "check"
    /\ (DOMAIN pins \ checked) \cap down /= {}
    /\ pc' = "blocked"
    /\ UNCHANGED <<base, src, stamp, down, past, pins, saved, checked, budget, record>>

Checked ==
    /\ pc = "check"
    /\ checked = DOMAIN pins
    /\ pc' = "record"
    /\ UNCHANGED <<base, src, stamp, down, past, pins, saved, checked, record, budget>>

(* The evidence describes the bytes that were built, which the build still holds. *)
Record ==
    /\ pc = "record"
    /\ record' = [k \in DOMAIN pins |-> IF Fault = "SecondRead" THEN Now(k) ELSE Value(k)]
    /\ pc' = "done"
    /\ UNCHANGED <<base, src, stamp, down, past, pins, saved, checked, budget>>

Build == Read \/ Refuse \/ ReadAll \/ Again \/ Unchecked \/ Checked \/ Record
Next == Edit \/ Fail \/ Recover \/ Build

Spec == Init /\ [][Next]_vars
Progress == Spec /\ WF_vars(Build)
Unfair == Spec

----------------------------------------------------------------------------
(* What an answer was built from was all live at one moment. Only a capture and a stamped tree
   promise this. *)
OneSnapshot ==
    pc = "done" => \E s \in past : \A k \in DOMAIN pins : s[k] = Value(k)

(* There, an answer is the one a fresh build of that snapshot gives. *)
AnswerIsFresh ==
    pc = "done" => \E s \in past : Value("Sel") = s.Sel /\ Answer(pins) = s[s.Sel]

(* Every tree promises the rest. A build of the recorded contents alone reads all of them and
   nothing else, and gives the same answer. *)
RecordIsWhatWasBuilt ==
    pc = "done" => /\ record = [k \in DOMAIN pins |-> Value(k)]
                   /\ DOMAIN record = {"Sel", record["Sel"]}
                   /\ record[record["Sel"]] = Answer(pins)

EachWasThere ==
    \A k \in DOMAIN pins : \E s \in past : s[k] = Value(k)

(* Absence is something a build saw. *)
AbsenceWasSeen ==
    \A k \in DOMAIN pins \ {"Sel"} : Value(k) = Gone => \E s \in past : s[k] = Gone

(* A build reads, and stops for, only what a fresh build would open. *)
OnlyWhatIsNeeded ==
    \A k \in DOMAIN pins \ {"Sel"} : "Sel" \in DOMAIN pins /\ Value("Sel") = k

Ends == pc \in {"read", "check", "record"} ~> pc \in {"done", "blocked"}

----------------------------------------------------------------------------
NeverRestarted == ~(pc = "read" /\ budget.edits < MaxEdits /\ past = {src})
NeverBlocked == pc /= "blocked"
NeverFollowed ==
    ~(pc = "done" /\ Value("Sel") /= saved /\ src[saved] = Gone)
NeverMoved ==
    ~(pc = "done" /\ \E k \in DOMAIN pins : src[k] /= Value(k))
NeverMixed == Tree = "mutable" => OneSnapshot
NeverReturned == Tree = "compared" => OneSnapshot
NeverAbsent == ~(pc = "done" /\ Answer(pins) = Gone)
============================================================================
