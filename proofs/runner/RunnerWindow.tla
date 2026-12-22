---------------------------- MODULE RunnerWindow ----------------------------
(*
 * Bounded model of receive windows on one multiplexed connection: the
 * connection window every stream shares, one window per stream that is never
 * taken back once advertised, and the limit on handlers at work.
 *
 * It is `h2.engine` under Runner's Front. Bytes travel up in order and credit
 * comes back in order, each after any delay. A receiver charges both windows
 * as a byte arrives, holds it until its reader takes it, and owes it back.
 * Credit is due under `conn_credit_due` and `credit_stream`. A sender may
 * reset a stream with bytes under way, and a receiver may cancel one it has
 * not finished reading.
 *
 * Yamux has no connection window: W is then N * T, and nothing else changes.
 * A QUIC stream identity is never used twice and its credit is a total, so
 * the `reused_slot` mutant has no counterpart there.
 *
 * One unit is one byte. A stream sends Size bytes and then ends. A stream in
 * Stopped is never read.
 *)
EXTENDS Naturals, Integers, Sequences, FiniteSets, TLC

CONSTANTS
    Streams,    \* how many streams the sender opens, one after another
    N,          \* handlers at work at once
    W, T,       \* connection and stream window
    Size,       \* bytes per stream
    Stopped,    \* streams nobody reads
    Faults,     \* resets and cancels in one behaviour
    Mutant

Ids == 1..Streams
Slot(i) == i % N
Min(a, b) == IF a <= b THEN a ELSE b
RECURSIVE Sum(_, _)
Sum(S, f) == IF S = {} THEN 0
             ELSE LET i == CHOOSE i \in S : TRUE IN f[i] + Sum(S \ {i}, f)

VARIABLES
    \* sender
    sent,       \* bytes sent on each stream
    side,       \* "idle", "open", "done" or "reset"
    sConn, sStr,
    \* wire
    up, down,
    \* receiver
    rConn, rStr,
    held,       \* bytes a handler holds
    oweConn, oweStr,
    phase,      \* "none", "live", "ended" or "gone"
    work,       \* the handler has not finished
    faults

vars == <<sent, side, sConn, sStr, up, down, rConn, rStr, held, oweConn, oweStr,
          phase, work, faults>>

Init ==
    /\ sent = [i \in Ids |-> 0]
    /\ side = [i \in Ids |-> "idle"]
    /\ sConn = W
    /\ sStr = [i \in Ids |-> T]
    /\ up = <<>>
    /\ down = <<>>
    /\ rConn = W
    /\ rStr = [i \in Ids |-> T]
    /\ held = [i \in Ids |-> 0]
    /\ oweConn = 0
    /\ oweStr = [i \in Ids |-> 0]
    /\ phase = [i \in Ids |-> "none"]
    /\ work = [i \in Ids |-> FALSE]
    /\ faults = 0

------------------------------------------------------------------------------
\* Sender

Open(i) ==
    /\ side[i] = "idle"
    /\ \A j \in Ids : j < i => side[j] # "idle"
    /\ Cardinality({j \in Ids : side[j] = "open"}) < N
    /\ side' = [side EXCEPT ![i] = "open"]
    /\ up' = Append(up, [t |-> "open", i |-> i])
    /\ UNCHANGED <<sent, sConn, sStr, down, rConn, rStr, held, oweConn, oweStr, phase, work, faults>>

Send(i) ==
    /\ side[i] = "open"
    /\ sConn > 0
    /\ sStr[i] > 0
    /\ sent' = [sent EXCEPT ![i] = @ + 1]
    /\ side' = [side EXCEPT ![i] = IF sent[i] + 1 = Size THEN "done" ELSE @]
    /\ sConn' = sConn - 1
    /\ sStr' = [sStr EXCEPT ![i] = @ - 1]
    /\ up' = Append(up, [t |-> "data", i |-> i, end |-> sent[i] + 1 = Size])
    /\ UNCHANGED <<down, rConn, rStr, held, oweConn, oweStr, phase, work, faults>>

Reset(i) ==
    /\ side[i] = "open"
    /\ faults < Faults
    /\ faults' = faults + 1
    /\ side' = [side EXCEPT ![i] = "reset"]
    /\ up' = Append(up, [t |-> "reset", i |-> i])
    /\ UNCHANGED <<sent, sConn, sStr, down, rConn, rStr, held, oweConn, oweStr, phase, work>>

TakeCredit ==
    /\ down # <<>>
    /\ down' = Tail(down)
    /\ LET m == Head(down) IN
       \/ /\ m.t = "conn"
          /\ sConn' = sConn + m.n
          /\ UNCHANGED <<sStr, side>>
       \/ /\ m.t = "stream"
          /\ LET hit(j) == IF Mutant = "reused_slot"
                           THEN side[j] = "open" /\ Slot(j) = Slot(m.i)
                           ELSE side[j] = "open" /\ j = m.i
             IN sStr' = [j \in Ids |-> IF hit(j) THEN sStr[j] + m.n ELSE sStr[j]]
          /\ UNCHANGED <<sConn, side>>
       \/ /\ m.t = "reset"
          /\ side' = [side EXCEPT ![m.i] = IF @ = "open" THEN "reset" ELSE @]
          /\ UNCHANGED <<sConn, sStr>>
    /\ UNCHANGED <<sent, up, rConn, rStr, held, oweConn, oweStr, phase, work, faults>>

------------------------------------------------------------------------------
\* Receiver

\* A handler keeps its place until its work ends, whatever happened on the wire.
Busy == IF Mutant = "release_on_reset"
        THEN Cardinality({i \in Ids : work[i] /\ phase[i] # "gone"})
        ELSE Cardinality({i \in Ids : work[i]})

Take ==
    /\ up # <<>>
    /\ up' = Tail(up)
    /\ LET m == Head(up) IN
       \/ /\ m.t = "open"
          /\ IF Busy < N
             THEN /\ phase' = [phase EXCEPT ![m.i] = "live"]
                  /\ work' = [work EXCEPT ![m.i] = TRUE]
                  /\ UNCHANGED down
             ELSE /\ phase' = [phase EXCEPT ![m.i] = "gone"]
                  /\ down' = Append(down, [t |-> "reset", i |-> m.i])
                  /\ UNCHANGED work
          /\ UNCHANGED <<rConn, rStr, held, oweConn>>
       \/ /\ m.t = "data"
          /\ rConn' = rConn - 1
          /\ IF phase[m.i] = "live"
             THEN /\ rStr' = [rStr EXCEPT ![m.i] = @ - 1]
                  /\ held' = [held EXCEPT ![m.i] = @ + 1]
                  /\ phase' = [phase EXCEPT ![m.i] = IF m.end THEN "ended" ELSE @]
                  /\ UNCHANGED oweConn
             ELSE /\ oweConn' = IF Mutant = "discard_unpaid" THEN oweConn ELSE oweConn + 1
                  /\ UNCHANGED <<rStr, held, phase>>
          /\ UNCHANGED <<work, down>>
       \/ /\ m.t = "reset"
          /\ phase' = [phase EXCEPT ![m.i] = "gone"]
          /\ UNCHANGED <<rConn, rStr, held, oweConn, work, down>>
    /\ UNCHANGED <<sent, side, sConn, sStr, oweStr, faults>>

Read(i) ==
    /\ work[i]
    /\ i \notin Stopped
    /\ held[i] > 0
    /\ held' = [held EXCEPT ![i] = @ - 1]
    /\ oweConn' = oweConn + 1
    /\ oweStr' = [oweStr EXCEPT ![i] = IF phase[i] = "live" THEN @ + 1 ELSE @]
    /\ UNCHANGED <<sent, side, sConn, sStr, up, down, rConn, rStr, phase, work, faults>>

\* What an ending handler holds unread goes back exactly once.
GiveBack(i) ==
    /\ held' = [held EXCEPT ![i] = IF Mutant = "credit_twice" THEN @ ELSE 0]
    /\ oweConn' = IF Mutant = "keep_unread" THEN oweConn ELSE oweConn + held[i]

Cancel(i) ==
    /\ work[i]
    /\ phase[i] \in {"live", "ended"}
    /\ faults < Faults
    /\ faults' = faults + 1
    /\ phase' = [phase EXCEPT ![i] = "gone"]
    /\ down' = Append(down, [t |-> "reset", i |-> i])
    /\ work' = [work EXCEPT ![i] = Mutant = "credit_twice" /\ held[i] > 0]
    /\ GiveBack(i)
    /\ UNCHANGED <<sent, side, sConn, sStr, up, rConn, rStr, oweStr>>

Finish(i) ==
    /\ work[i]
    /\ \/ phase[i] = "ended" /\ held[i] = 0
       \/ phase[i] = "gone"
    /\ work' = [work EXCEPT ![i] = FALSE]
    /\ held' = [held EXCEPT ![i] = 0]
    /\ oweConn' = IF Mutant = "keep_unread" THEN oweConn ELSE oweConn + held[i]
    /\ UNCHANGED <<sent, side, sConn, sStr, up, down, rConn, rStr, oweStr, phase, faults>>

ConnDue == oweConn > 0
           /\ oweConn >= IF Mutant = "fixed_half" THEN W \div 2 ELSE Min(W \div 2, rConn)

GrantConn ==
    /\ ConnDue
    /\ rConn' = rConn + oweConn
    /\ oweConn' = 0
    /\ down' = Append(down, [t |-> "conn", n |-> oweConn])
    /\ UNCHANGED <<sent, side, sConn, sStr, up, rStr, held, oweStr, phase, work, faults>>

GrantStream(i) ==
    /\ phase[i] = "live"
    /\ oweStr[i] > 0
    /\ oweStr[i] >= T \div 2
    /\ rStr' = [rStr EXCEPT ![i] = @ + oweStr[i]]
    /\ oweStr' = [oweStr EXCEPT ![i] = 0]
    /\ down' = Append(down, [t |-> "stream", i |-> i, n |-> oweStr[i]])
    /\ UNCHANGED <<sent, side, sConn, sStr, up, rConn, held, oweConn, phase, work, faults>>

Next == \/ Take \/ TakeCredit \/ GrantConn
        \/ \E i \in Ids : Open(i) \/ Send(i) \/ Reset(i) \/ Read(i) \/ Cancel(i)
                          \/ Finish(i) \/ GrantStream(i)

\* The wire delivers, readers outside Stopped read, handlers return once their
\* stream is over, and due credit is written. Resets and cancels owe nothing.
Fair == /\ WF_vars(Take) /\ WF_vars(TakeCredit) /\ WF_vars(GrantConn)
        /\ \A i \in Ids : /\ WF_vars(Open(i)) /\ WF_vars(Send(i)) /\ WF_vars(Read(i))
                          /\ WF_vars(Finish(i)) /\ WF_vars(GrantStream(i))

Spec == Init /\ [][Next]_vars /\ Fair

------------------------------------------------------------------------------
UpData(i) == Len(SelectSeq(up, LAMBDA m : m.t = "data" /\ m.i = i))
AllUp == Len(SelectSeq(up, LAMBDA m : m.t = "data"))
RECURSIVE Credit(_, _)
Credit(ms, i) == IF ms = <<>> THEN 0
                 ELSE (IF i = 0 THEN IF Head(ms).t = "conn" THEN Head(ms).n ELSE 0
                       ELSE IF Head(ms).t = "stream" /\ Head(ms).i = i THEN Head(ms).n ELSE 0)
                      + Credit(Tail(ms), i)

\* Every byte of the connection window is in exactly one place.
Conserved ==
    /\ sConn + AllUp + Credit(down, 0) = rConn
    /\ rConn + Sum(Ids, held) + oweConn = W

StreamConserved ==
    \A i \in Ids : (side[i] = "open" /\ phase[i] = "live") =>
        /\ sStr[i] + UpData(i) + Credit(down, i) = rStr[i]
        /\ rStr[i] + held[i] + oweStr[i] = T

\* No sender that respects its credit can break the receiver's bounds.
WithinWindows ==
    /\ rConn >= 0
    /\ \A i \in Ids : rStr[i] >= 0 /\ held[i] <= T
    /\ Sum(Ids, held) <= W

WorkBounded == Cardinality({i \in Ids : work[i]}) <= N

\* Every stream with a reader ends, however long the others are left unread.
Served == \A i \in Ids \ Stopped : (side[i] = "open") ~> (side[i] \in {"done", "reset"})

\* Witnesses
NoLateData == ~(up # <<>> /\ Head(up).t = "data" /\ phase[Head(up).i] = "gone")
NoStaleCredit == ~(down # <<>> /\ Head(down).t = "stream" /\ side[Head(down).i] = "reset")
NoRefusal == \A i \in Ids : ~(phase[i] = "gone" /\ ~work[i] /\ side[i] = "open" /\ sent[i] = 0 /\ faults = 0)
NoEmptyWindow == sConn > 0
=============================================================================
