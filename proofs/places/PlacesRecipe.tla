---------------------------- MODULE PlacesRecipe ----------------------------
\* Launch, admission 2-4 and publication through the synced pending record.
\* Each client names a different recipe. Keys stand for typed, verified objects.
\* Assembly and remote publication either succeed before the pending sync or
\* refuse. Only code objects are collected. Published roots never expire here.
EXTENDS Naturals

CONSTANT Fault

Clients == 1..2
Size == [shared |-> 1, left |-> 2, right |-> 3]
Objects == DOMAIN Size
Closure(i) == {"shared", IF i = 1 THEN "left" ELSE "right"}
Total(f) == f.shared + f.left + f.right
Listed(keys) == [k \in Objects |-> IF k \in keys THEN Size[k] ELSE 0]
AttemptLimit == 3
HostLimit == 5

VARIABLES
    attempt,      \* per client: phase, reservations, single reply, charge, private bytes
    durable,      \* objects through directory sync, including unrooted ones
    published,    \* recipes with a durable pending record
    host,         \* one crash, at any boundary
    retried       \* at most one retry across the two clients

vars == <<attempt, durable, published, host, retried>>

Empty(phase) == [phase |-> phase, held |-> {}, want |-> {}, charge |-> 0,
                 bytes |-> Listed({})]
Closed(i) == attempt[i].phase \in {"failed", "limit", "lost", "done", "replayed"}
Locked == \E i \in Clients : attempt[i].phase = "reserved"
Used == attempt[1].charge + attempt[2].charge
Roots == UNION {Closure(i) : i \in published}
Pins == UNION {attempt[i].held : i \in Clients}

Init ==
    /\ attempt = [i \in Clients |-> Empty("ready")]
    /\ durable = {"shared"}
    /\ published = {}
    /\ host = "up"
    /\ retried = FALSE

SetAttempt(i, a) == attempt' = [attempt EXCEPT ![i] = a]
Local(i, a) ==
    /\ SetAttempt(i, a)
    /\ UNCHANGED <<durable, published, host, retried>>

\* Only the negative world takes a snapshot before acquiring the lock.
LookAhead(i) ==
    /\ Fault = "LackFirst" /\ attempt[i].phase = "ready"
    /\ Local(i, [attempt[i] EXCEPT !.phase = "looked", !.want = Closure(i) \ durable])

Reserve(i) ==
    /\ ~Locked
    /\ attempt[i].phase = (IF Fault = "LackFirst" THEN "looked" ELSE "ready")
    /\ Local(i, [attempt[i] EXCEPT !.phase = "reserved", !.held = Closure(i) \cap durable])

Lack(i) ==
    /\ attempt[i].phase = "reserved"
    /\ Local(i, [attempt[i] EXCEPT !.phase = "budget",
                 !.want = IF Fault = "LackFirst" THEN @ ELSE Closure(i) \ durable])

Answer(i) ==
    LET a == attempt[i]
        n == Total(Listed(a.want))
    IN  /\ a.phase = "budget"
        /\ IF n > AttemptLimit THEN Local(i, Empty("failed"))
           ELSE IF Used + n > HostLimit THEN Local(i, Empty("limit"))
           ELSE Local(i, [a EXCEPT !.phase = "receive", !.charge = n])

\* One byte at a time, in any order. Bad frames, duplicates, unsolicited
\* objects and timeouts all take the refusal edge without retaining bytes.
Receive(i) ==
    LET a == attempt[i] IN
    /\ a.phase = "receive"
    /\ \E k \in a.want :
        /\ a.bytes[k] < Size[k]
        /\ Local(i, [a EXCEPT !.bytes[k] = @ + 1])

Admit(i) ==
    LET a == attempt[i] IN
    /\ a.phase = "receive" /\ a.bytes = Listed(a.want)
    /\ Local(i, [a EXCEPT !.phase = "admitted"])

\* Installing or reusing one object and pinning it is atomic with collection.
\* Unsynced writes are private. A crash can strand a synced prefix.
Sync(i) ==
    LET a == attempt[i] IN
    /\ a.phase = "admitted" /\ ~Locked
    /\ \E k \in a.want \ a.held :
        /\ durable' = durable \cup {k}
        /\ SetAttempt(i, [a EXCEPT !.held = @ \cup {k}])
    /\ UNCHANGED <<published, host, retried>>

Publish(i) ==
    /\ attempt[i].phase = "admitted" /\ ~Locked
    /\ (attempt[i].held = Closure(i) \/ Fault = "EarlyPublish")
    /\ published' = published \cup {i}
    /\ SetAttempt(i, Empty("ack"))
    /\ UNCHANGED <<durable, host, retried>>

Collect ==
    LET protected == IF Fault = "IgnorePins" THEN Roots ELSE Roots \cup Pins IN
    /\ ~Locked
    /\ \E k \in durable \ protected : durable' = durable \ {k}
    /\ UNCHANGED <<attempt, published, host, retried>>

Ack(i) == attempt[i].phase = "ack" /\ Local(i, Empty("done"))
Refuse(i) ==
    /\ attempt[i].phase \in {"ready", "receive", "admitted"}
    /\ Local(i, Empty("failed"))
Disconnect(i) == ~Closed(i) /\ Local(i, Empty("failed"))

\* A lost reply leaves the pending record authoritative across reopen.
Retry(i) ==
    /\ ~retried /\ attempt[i].phase \in {"failed", "limit", "lost"}
    /\ retried' = TRUE
    /\ SetAttempt(i, Empty(CASE attempt[i].phase = "lost" -> "replayed"
                             [] i \in published /\ attempt[i].phase # "lost" -> "done"
                             [] OTHER -> "ready"))
    /\ UNCHANGED <<host, durable, published>>

Crash ==
    /\ host = "up" /\ host' = "down"
    /\ UNCHANGED <<attempt, durable, published, retried>>
Restart ==
    /\ host = "down" /\ host' = "reopened"
    /\ attempt' = [i \in Clients |->
        CASE Closed(i) -> attempt[i]
          [] attempt[i].phase = "ack" -> Empty("lost")
          [] OTHER -> Empty("failed")]
    /\ UNCHANGED <<durable, published, retried>>

Drive(i) ==
    /\ host # "down"
    /\ (LookAhead(i) \/ Reserve(i) \/ Lack(i) \/ Answer(i) \/ Admit(i)
        \/ Sync(i) \/ Publish(i) \/ Ack(i))
Input(i) ==
    /\ host # "down" /\ attempt[i].phase = "receive"
    /\ attempt[i].bytes # Listed(attempt[i].want)
    /\ (Receive(i) \/ Refuse(i))

Next ==
    \/ Crash \/ Restart
    \/ \E i \in Clients : Drive(i) \/ Input(i)
    \/ /\ host # "down"
       /\ (Collect \/ \E i \in Clients : Disconnect(i) \/ Refuse(i) \/ Retry(i))

Spec == Init /\ [][Next]_vars
Complete ==
    /\ Roots \subseteq durable
    /\ \A i \in Clients : attempt[i].phase \in {"ack", "lost", "done", "replayed"} => i \in published
Reserved == Pins \subseteq durable
Covered ==
    \A i \in Clients :
        LET a == attempt[i] IN
        a.phase \in {"budget", "receive", "admitted"} => a.held \cup a.want = Closure(i)
Bounded ==
    /\ Used <= HostLimit
    /\ \A i \in Clients :
        LET a == attempt[i] IN
        /\ Total(a.bytes) <= a.charge /\ a.charge <= AttemptLimit
        /\ \A k \in Objects : a.bytes[k] <= Listed(a.want)[k]
        /\ a.phase \in {"receive", "admitted"} => a.charge = Total(Listed(a.want))
Released ==
    \A i \in Clients :
        Closed(i) \/ attempt[i].phase = "ack" => attempt[i] = Empty(attempt[i].phase)
OneRound ==
    [][\A i \in Clients :
        attempt[i].phase \in {"receive", "admitted"} /\ ~Closed(i)'
        /\ attempt'[i].phase # "ack" =>
            /\ attempt'[i].phase \in {"receive", "admitted"}
            /\ attempt'[i].want = attempt[i].want
            /\ attempt'[i].charge = attempt[i].charge]_vars

\* Weak fairness of restart and each host worker suffices for internal work
\* because crashes and retries are bounded. Each incomplete stream also needs
\* eventual input or timeout. No fairness of collection or retry is assumed.
Silent == Spec /\ WF_vars(Restart) /\ \A i \in Clients : WF_vars(Drive(i))
Live == Silent /\ \A i \in Clients : WF_vars(Input(i))
Finished == <>[](Released /\ \A i \in Clients : Closed(i))

NeverShared == ~(\A i \in Clients : "shared" \in attempt[i].held /\ Total(attempt[i].bytes) > 0)
NeverPublished == ~(published = Clients /\ \A i \in Clients : attempt[i].phase = "done")
NeverReplayed == ~(\E i \in published : attempt[i].phase = "replayed" /\ host = "reopened")
NeverLimited == ~(\E i \in Clients : attempt[i].phase = "limit")
=============================================================================
