----------------------------- MODULE RunnerRelay -----------------------------
EXTENDS Naturals, FiniteSets
CONSTANT Mutant

\* Two equal Stream attempts and two independent local calls. One Head slot
\* represents the last free slot. A session always has another batch ready.
Calls == 1..4
Key(i) == IF i = 2 THEN 1 ELSE i
Keys(S) == {Key(i) : i \in S}
VARIABLES fresh, owed, pending, inbox, ws, expired, gone, answers, lost, bad
vars == <<fresh, owed, pending, inbox, ws, expired, gone, answers, lost, bad>>
Live == owed \ (expired \cup gone)
Room == inbox = {} /\ ~ws /\ ~lost
Cap(i) == Cardinality(owed) < 3 /\ Cardinality(pending \cup inbox \cup {Key(i)}) <= 2
Answer(S) ==
    /\ answers' = [i \in Calls |-> IF i \in S THEN answers[i]+1 ELSE answers[i]]
    /\ owed' = owed \ S

Init ==
    /\ fresh = Calls /\ owed = {} /\ pending = {} /\ inbox = {}
    /\ expired = {} /\ gone = {} /\ answers = [i \in Calls |-> 0]
    /\ ws = FALSE /\ lost = FALSE /\ bad = FALSE

Ask(i) ==
    /\ i \in fresh /\ fresh' = fresh \ {i}
    /\ IF ~lost /\ Cap(i)
       THEN /\ owed' = owed \cup {i}
            /\ pending' = (pending \cup {Key(i)}) \ inbox
            /\ UNCHANGED answers
       ELSE /\ Answer({i}) /\ UNCHANGED pending
    /\ UNCHANGED <<inbox, ws, expired, gone, lost, bad>>

Leave(i) ==
    /\ i \in Live
    /\ \/ expired' = expired \cup {i} /\ UNCHANGED gone
       \/ gone' = gone \cup {i} /\ UNCHANGED expired
    /\ UNCHANGED <<fresh, owed, pending, inbox, ws, answers, lost, bad>>

\* Disconnect after forwarding abandons the receiver, not the position.
Sweep ==
    LET end == (owed \ Live) \cap {i \in Calls : i \in expired \/ Key(i) \in pending}
    IN /\ end # {} /\ Answer(end) /\ pending' = pending \cap Keys(owed')
       /\ UNCHANGED <<fresh, inbox, ws, expired, gone, lost, bad>>

Post ==
    /\ Room /\ pending # {}
    /\ \A k \in pending : k \in Keys(Live)
    /\ \E chosen \in SUBSET Live :
         /\ Keys(chosen) = pending /\ Cardinality(chosen) = Cardinality(pending)
         /\ inbox' = Keys(chosen)
         /\ bad' = bad \/ ~ (chosen \subseteq Live) \/ inbox' # pending
    /\ pending' = {}
    /\ UNCHANGED <<fresh, owed, ws, expired, gone, answers, lost>>

Session ==
    /\ Room /\ ws' = TRUE
    /\ UNCHANGED <<fresh, owed, pending, inbox, expired, gone, answers, lost, bad>>

Told ==
    /\ ws \/ inbox # {}
    /\ Answer({i \in owed : Key(i) \in inbox})
    /\ inbox' = {} /\ ws' = FALSE
    /\ UNCHANGED <<fresh, pending, expired, gone, lost, bad>>

Lose ==
    /\ ~lost /\ lost' = TRUE /\ Answer({i \in owed : Key(i) \in pending})
    /\ pending' = {} /\ ws' = FALSE /\ UNCHANGED inbox
    /\ UNCHANGED <<fresh, expired, gone, bad>>

Renew == /\ ~lost /\ fresh = {} /\ owed = {} /\ inbox = {}
         /\ fresh' = Calls /\ answers' = [i \in Calls |-> 0]
         /\ expired' = {} /\ gone' = {}
         /\ UNCHANGED <<owed, pending, inbox, ws, lost, bad>>

Next == (\E i \in Calls : Ask(i) \/ Leave(i)) \/ Post \/ Sweep \/ Session \/ Told \/ Lose \/ Renew
        \/ (lost /\ fresh = {} /\ inbox = {} /\ UNCHANGED vars)
Spec == Init /\ [][Next]_vars /\ WF_vars(Told) /\ WF_vars(Sweep)
             /\ SF_vars(Post) /\ SF_vars(Session)

Bounded == /\ Cardinality(owed) <= 3 /\ Cardinality(pending \cup inbox) <= 2
           /\ Keys(owed) \subseteq (pending \cup inbox)
           /\ pending \cap inbox = {} /\ (ws => inbox = {})
AnsweredOnce == \A i \in Calls : answers[i] + Cardinality({i} \cap owed)
                                  + Cardinality({i} \cap fresh) = 1
SafeStart == ~bad
Progress == /\ \A i \in Calls : (i \in owed) ~> (answers[i] = 1)
            /\ []<>(ws \/ lost)
=============================================================================
