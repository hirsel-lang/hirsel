----------------------------- MODULE WicketClose -----------------------------
(* How streams of one Wicket connection end (tools/perf/portable/wicket). One   *)
(* direction: a sender opens streams with consecutive ids on an ordered wire,   *)
(* and the receiver lends a fixed budget, frees a slot only by RETIRE and never *)
(* promises more than it has. Readers in Stuck never read and never stop.       *)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS Mutant, Ids, Slots, Base, Pool, Size, Stuck

ASSUME Mutant = "none"

VARIABLES fwd, back, snd, rcv, late

vars == <<fwd, back, snd, rcv, late>>

NoSend == [state |-> "none", limit |-> 0, sent |-> 0]
NoRecv == [state |-> "none", limit |-> 0, got |-> 0, read |-> 0, end |-> "open",
           stopped |-> FALSE]

Init ==
    /\ fwd = <<>>
    /\ back = <<>>
    /\ snd = [i \in 1..Ids |-> NoSend]
    /\ rcv = [i \in 1..Ids |-> NoRecv]
    /\ late = {}

Max(a, b) == IF a > b THEN a ELSE b

LiveSends == {i \in 1..Ids : snd[i].state \in {"open", "ended"}}
LiveRecvs == {i \in 1..Ids : rcv[i].state = "live"}

Due(r) == IF r.end = "open" THEN r.limit - r.read ELSE r.got - r.read
Extra(r) == Max(Due(r), Base) - Base

RECURSIVE Lent(_, _)
Lent(f, S) ==
    IF S = {} THEN 0 ELSE LET i == CHOOSE i \in S : TRUE IN Extra(f[i]) + Lent(f, S \ {i})

(* ---- sender ---- *)

Open(i) ==
    /\ snd[i].state = "none"
    /\ \A j \in 1..(i - 1) : snd[j].state # "none"
    /\ Cardinality(LiveSends) < Slots
    /\ snd' = [snd EXCEPT ![i] = [state |-> "open", limit |-> Base, sent |-> 0]]
    /\ fwd' = Append(fwd, <<"OPEN", i>>)
    /\ UNCHANGED <<back, rcv, late>>

Send(i) ==
    /\ snd[i].state = "open"
    /\ snd[i].sent < snd[i].limit
    /\ snd[i].sent < Size
    /\ snd' = [snd EXCEPT ![i].sent = @ + 1]
    /\ fwd' = Append(fwd, <<"DATA", i>>)
    /\ UNCHANGED <<back, rcv, late>>

End(i, how) ==
    /\ snd[i].state = "open"
    /\ how = "FIN" => snd[i].sent = Size
    /\ snd' = [snd EXCEPT ![i].state = "ended"]
    /\ fwd' = Append(fwd, <<how, i>>)
    /\ UNCHANGED <<back, rcv, late>>

Hear ==
    /\ back # <<>>
    /\ back' = Tail(back)
    /\ LET m == Head(back) IN
       LET i == m[2] IN
       CASE m[1] = "GRANT" ->
              /\ snd' = [snd EXCEPT ![i].limit = Max(@, m[3])]
              /\ late' = IF snd[i].state = "ended" THEN late \cup {"grant"} ELSE late
              /\ UNCHANGED fwd
         [] m[1] = "STOP" ->
              IF snd[i].state = "open"
              THEN /\ snd' = [snd EXCEPT ![i].state = "ended"]
                   /\ fwd' = Append(fwd, <<"RESET", i>>)
                   /\ UNCHANGED late
              ELSE late' = late \cup {"stop"} /\ UNCHANGED <<snd, fwd>>
         [] m[1] = "RETIRE" ->
              /\ snd' = [snd EXCEPT ![i].state = "gone"]
              /\ UNCHANGED <<fwd, late>>
    /\ UNCHANGED rcv

(* ---- receiver ---- *)

Arrive ==
    /\ fwd # <<>>
    /\ fwd' = Tail(fwd)
    /\ LET i == Head(fwd)[2] IN
       CASE Head(fwd)[1] = "OPEN" ->
              rcv' = [rcv EXCEPT ![i] = [NoRecv EXCEPT !.state = "live", !.limit = Base]]
         [] Head(fwd)[1] = "DATA" ->
              rcv' = [rcv EXCEPT ![i].got = @ + 1,
                                 ![i].read = IF rcv[i].stopped THEN @ + 1 ELSE @]
         [] Head(fwd)[1] \in {"FIN", "RESET"} ->
              rcv' = [rcv EXCEPT ![i].end = Head(fwd)[1]]
    /\ UNCHANGED <<back, snd, late>>

Read(i) ==
    /\ i \notin Stuck
    /\ rcv[i].state = "live"
    /\ ~rcv[i].stopped
    /\ rcv[i].read < rcv[i].got
    /\ rcv' = [rcv EXCEPT ![i].read = @ + 1]
    /\ UNCHANGED <<fwd, back, snd, late>>

Stop(i) ==
    /\ i \notin Stuck
    /\ rcv[i].state = "live"
    /\ ~rcv[i].stopped
    /\ rcv[i].end = "open"
    /\ rcv' = [rcv EXCEPT ![i].stopped = TRUE, ![i].read = rcv[i].got]
    /\ back' = Append(back, <<"STOP", i>>)
    /\ UNCHANGED <<fwd, snd, late>>

(* The limit is an offset, so a grant heard late or twice adds nothing. *)
Grant(i) ==
    /\ rcv[i].state = "live"
    /\ rcv[i].end = "open"
    /\ ~rcv[i].stopped
    /\ rcv[i].limit < Size
    /\ LET next == [rcv EXCEPT ![i].limit = @ + 1] IN
       /\ Lent(next, LiveRecvs) <= Pool
       /\ rcv' = next
    /\ back' = Append(back, <<"GRANT", i, rcv[i].limit + 1>>)
    /\ UNCHANGED <<fwd, snd, late>>

Retire(i) ==
    /\ i \notin Stuck
    /\ rcv[i].state = "live"
    /\ rcv[i].end = "RESET" \/ (rcv[i].end = "FIN" /\ rcv[i].read = rcv[i].got)
    /\ rcv' = [rcv EXCEPT ![i].state = "gone"]
    /\ back' = Append(back, <<"RETIRE", i>>)
    /\ UNCHANGED <<fwd, snd, late>>

Next ==
    \/ Hear
    \/ Arrive
    \/ \E i \in 1..Ids :
        \/ Open(i) \/ Send(i) \/ End(i, "FIN") \/ End(i, "RESET")
        \/ Read(i) \/ Stop(i) \/ Grant(i) \/ Retire(i)

(* Nobody has to reset or stop. Everyone else keeps going. *)
Spec ==
    /\ Init
    /\ [][Next]_vars
    /\ WF_vars(Hear)
    /\ WF_vars(Arrive)
    /\ \A i \in 1..Ids :
        /\ WF_vars(Open(i)) /\ WF_vars(Send(i)) /\ WF_vars(End(i, "FIN"))
        /\ WF_vars(Read(i)) /\ SF_vars(Grant(i)) /\ WF_vars(Retire(i))

(* ---- laws ---- *)

(* Bytes on their way or unread never pass the budget. *)
Unread == [i \in 1..Ids |-> snd[i].sent - rcv[i].read]

RECURSIVE Total(_, _)
Total(f, S) == IF S = {} THEN 0 ELSE LET i == CHOOSE i \in S : TRUE IN f[i] + Total(f, S \ {i})

Bounded ==
    /\ Lent(rcv, LiveRecvs) <= Pool
    /\ Total(Unread, LiveSends) <= Slots * Base + Pool
    /\ Cardinality(LiveRecvs) <= Slots

(* Every frame on the wire names a stream its reader still knows. *)
Named ==
    /\ \A k \in 1..Len(fwd) :
        LET i == fwd[k][2] IN
        IF fwd[k][1] = "OPEN" THEN rcv[i].state = "none"
        ELSE rcv[i].state = "live" \/ \E j \in 1..(k - 1) : fwd[j] = <<"OPEN", i>>
    /\ \A k \in 1..Len(back) : snd[back[k][2]].state \in {"open", "ended"}

(* A whole stream arrives whole. *)
Whole == \A i \in 1..Ids : rcv[i].end = "FIN" => rcv[i].got = Size

(* Every stream but those of stuck readers ends at both sides. *)
Ends == \A i \in (1..Ids) \ Stuck : <>(snd[i].state = "gone" /\ rcv[i].state = "gone")

NoLateGrant == "grant" \notin late
NoLateStop == "stop" \notin late
NoReuseBesideStuck ==
    ~(\E i \in Stuck : rcv[i].state = "live" /\ \E j \in 1..Ids : rcv[j].state = "gone")
=============================================================================
