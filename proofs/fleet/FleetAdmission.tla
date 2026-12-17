--------------------------- MODULE FleetAdmission ---------------------------
EXTENDS Naturals, FiniteSets
CONSTANT Fault
Catalogs == {"control", "worker"}
Requests == {1, 2}
Keys == Catalogs \X Requests
Child(c, id, v) ==
    [catalog |-> c, requestId |-> id, role |-> IF v = 1 THEN c ELSE "peer",
     operation |-> IF v = 1 THEN "admission" ELSE "replace", predecessor |-> v - 1, digest |-> v]
Plans == {[c \in Catalogs |-> Child(c, ids[c], v)] : ids \in [Catalogs -> Requests], v \in {1, 2}}
Empty == [c \in Catalogs |-> Child(c, 0, 1)]
Attempts(x) ==
    {x, [x EXCEPT !.role = IF @ = "peer" THEN x.catalog ELSE "peer"],
     [x EXCEPT !.operation = IF @ = "admission" THEN "replace" ELSE "admission"],
     [x EXCEPT !.predecessor = 1 - @], [x EXCEPT !.digest = 3 - @]}
KeyOf(x) == <<x.catalog, x.requestId>>
Reply(x, verdict, receipt) == [child |-> x, verdict |-> verdict, receipt |-> receipt]
Absent(c) == Reply(Empty[c], "Absent", 0)
Answer(source, result) == [source |-> source, result |-> result]
Unknown(c) == Answer("none", Absent(c))
NoKnowledge == [c \in Catalogs |-> Unknown(c)]

VARIABLES client, saved, active, operator, hostCrash, clientCrash, phase,
          receipts, effects, replies, lost, known, pinned, placement, wrongApproval, conflict, recovered
vars == <<client, saved, active, operator, hostCrash, clientCrash, phase,
          receipts, effects, replies, lost, known, pinned, placement, wrongApproval, conflict, recovered>>
durable == <<saved, receipts, effects, placement>>
Key(c) == KeyOf(active[c])
CatalogRev(c) == Cardinality({k \in Keys : k[1] = c /\ receipts[k].verdict # "Absent"})
Ready(c) == client = "running" /\ c \in operator /\ known[c] = Unknown(c) /\ Cardinality(replies) < 2
Approved(c) == known[c].result.verdict = "Committed"
Complete == \A c \in Catalogs : Approved(c)

Init ==
    /\ client = "idle" /\ saved = Empty /\ active = Empty
    /\ operator = Catalogs /\ hostCrash = FALSE /\ clientCrash = FALSE
    /\ phase = [c \in Catalogs |-> "new"]
    /\ receipts = [k \in Keys |-> Absent(k[1])] /\ effects = [k \in Keys |-> 0]
    /\ replies = {} /\ lost = {} /\ known = NoKnowledge /\ placement = "none"
    /\ pinned = [c \in Catalogs |-> [rev |-> 0, result |-> Absent(c)]]
    /\ recovered = FALSE /\ wrongApproval = FALSE /\ conflict = FALSE

Plan ==
    /\ client = "idle"
    /\ client' = "planned" /\ active' \in Plans
    /\ UNCHANGED <<durable, operator, hostCrash, clientCrash, phase, replies, lost, known, pinned, wrongApproval, conflict, recovered>>

Reviewed ==
    /\ client = "planned"
    /\ saved' = active /\ client' = "running"
    /\ UNCHANGED <<active, operator, hostCrash, clientCrash, phase, receipts, effects,
                   replies, lost, known, pinned, placement, wrongApproval, conflict, recovered>>

Admit(c, x) ==
    /\ Ready(c) /\ phase[c] \in {"new", "waiting"}
    /\ LET prior == receipts[Key(c)]
           matches == x = active[c] /\ (prior.verdict = "Absent" \/ prior.child = x)
           accept == matches \/ Fault = "KeyOnly"
           replay == prior.verdict # "Absent"
       IN /\ phase' = [phase EXCEPT ![c] = IF accept /\ ~replay THEN "admitted" ELSE @]
          /\ replies' = IF ~accept THEN replies \cup {Reply(x, "Conflict", 0)}
                        ELSE IF replay THEN replies \cup {prior} ELSE replies
          /\ conflict' = (conflict \/ (accept /\ x # active[c]))
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, lost, known, pinned, wrongApproval, recovered>>

Record(c, verdict) ==
    LET k == Key(c)
        result == Reply(active[c], verdict, 10 + active[c].requestId)
    IN /\ receipts[k].verdict = "Absent"
       /\ receipts' = [receipts EXCEPT ![k] = result]
       /\ effects' = [effects EXCEPT ![k] = IF verdict = "Committed" THEN @ + 1 ELSE @]
       /\ replies' = replies \cup {result}

Decide(c, approval) ==
    /\ Ready(c) /\ phase[c] = "admitted"
    /\ LET accept == approval = active[c].catalog /\ approval \in operator
       IN /\ phase' = [phase EXCEPT ![c] = IF accept THEN "approved" ELSE "held"]
          /\ IF accept THEN UNCHANGED <<receipts, effects, replies>>
             ELSE Record(c, IF approval = "conflict" THEN "Conflict" ELSE "Refused")
          /\ wrongApproval' = (wrongApproval \/ (accept /\ approval # saved[c].catalog))
    /\ UNCHANGED <<client, active, saved, placement, operator, hostCrash, clientCrash, lost, known, pinned, conflict, recovered>>

Commit(c, x) ==
    /\ Ready(c) /\ phase[c] = "approved"
    /\ IF x = active[c] /\ receipts[Key(c)].verdict = "Absent"
       THEN /\ Record(c, "Committed")
            /\ phase' = [phase EXCEPT ![c] = "waiting"]
       ELSE /\ replies' = replies \cup {Reply(x, "Conflict", 0)}
            /\ UNCHANGED <<receipts, effects, phase>>
    /\ UNCHANGED <<client, active, saved, operator, hostCrash, clientCrash, lost, known, pinned, placement, wrongApproval, conflict, recovered>>

ChildResult(r) ==
    /\ r \in replies /\ client = "running"
    /\ LET c == r.child.catalog
           matches == IF Fault = "KeyJoin" THEN KeyOf(r.child) = Key(c)
                      ELSE r.child = active[c] /\ r = receipts[Key(c)]
       IN known' = IF matches /\ (known[c] = Unknown(c) \/ Fault = "Late")
                   THEN [known EXCEPT ![c] = Answer("delivery", r)] ELSE known
    /\ replies' = replies \ {r}
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, phase, lost, pinned, wrongApproval, conflict, recovered>>

LoseReply(r) ==
    /\ r \in replies
    /\ replies' = replies \ {r}
    /\ lost' = IF r.verdict = "Committed" THEN lost \cup {r.child.catalog} ELSE lost
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, phase, known, pinned, wrongApproval, conflict, recovered>>

CrashClient ==
    /\ client = "running" /\ ~clientCrash
    /\ clientCrash' = TRUE /\ client' = "down" /\ active' = Empty /\ known' = NoKnowledge
    /\ UNCHANGED <<durable, operator, hostCrash, phase, replies, lost, pinned, wrongApproval, conflict, recovered>>

CrashHost(c) ==
    /\ ~hostCrash /\ client \in {"running", "down", "recovering"}
    /\ hostCrash' = TRUE /\ phase' = [phase EXCEPT ![c] = "new"]
    /\ replies' = {r \in replies : r.child.catalog # c}
    /\ UNCHANGED <<client, active, durable, operator, clientCrash, lost, known, pinned, wrongApproval, conflict, recovered>>

Resume ==
    /\ client = "down"
    /\ client' = "recovering"
    /\ active' = [c \in Catalogs |-> IF Fault = "Fresh" /\ c \in lost
                                    THEN [saved[c] EXCEPT !.requestId = 3 - @] ELSE saved[c]]
    /\ UNCHANGED <<durable, operator, hostCrash, clientCrash, phase, replies, lost, known, pinned, wrongApproval, conflict, recovered>>

Reconcile ==
    /\ client = "recovering"
    /\ client' = "running"
    /\ pinned' = [c \in Catalogs |-> [rev |-> CatalogRev(c), result |-> receipts[Key(c)]]]
    /\ known' = [c \in Catalogs |-> LET r == pinned'[c].result IN
                  IF r.verdict = "Absent" \/ (Fault = "Forget" /\ r.verdict = "Refused")
                  THEN Unknown(c) ELSE Answer("reconcile", r)]
    /\ recovered' = ("control" \in lost /\ known'["control"].result.verdict = "Committed"
                      /\ active["control"] = saved["control"])
    /\ phase' = [c \in Catalogs |-> "new"]
    /\ UNCHANGED <<active, durable, operator, hostCrash, clientCrash, replies, lost, wrongApproval, conflict>>

PrincipalWithdrawn(c) ==
    /\ c \in operator /\ operator' = operator \ {c}
    /\ UNCHANGED <<client, active, durable, hostCrash, clientCrash, phase, replies, lost, known, pinned, wrongApproval, conflict, recovered>>

Assign ==
    /\ client = "running" /\ placement # "placed"
    /\ ~Complete \/ "control" \in operator
    /\ placement' = IF Complete THEN "placed"
                    ELSE IF recovered /\ Approved("control") /\ phase["worker"] = "held"
                         THEN "partial" ELSE "blocked"
    /\ UNCHANGED <<client, saved, active, operator, hostCrash, clientCrash, phase,
                   receipts, effects, replies, lost, known, pinned, wrongApproval, conflict, recovered>>

Next ==
    \/ Plan \/ Reviewed \/ CrashClient \/ Resume \/ Reconcile \/ Assign
    \/ \E c \in Catalogs :
        \/ /\ Ready(c)
           /\ \/ \E x \in Attempts(active[c]) : Admit(c, x) \/ Commit(c, x)
              \/ \E a \in Catalogs \cup {"hold", "conflict"} : Decide(c, a)
        \/ PrincipalWithdrawn(c) \/ CrashHost(c)
    \/ \E r \in replies : ChildResult(r) \/ LoseReply(r)
Spec == Init /\ [][Next]_vars

PrincipalScope == ~wrongApproval
NoConflict == ~conflict /\ \A k \in Keys : receipts[k].verdict # "Absent" => receipts[k].child = saved[k[1]]
OneLogicalChild == \A c \in Catalogs : effects[<<c,1>>] + effects[<<c,2>>] <= 1
NoMissingChild ==
    placement = "placed" => /\ saved \in Plans
                            /\ \A c \in Catalogs : receipts[KeyOf(saved[c])].verdict = "Committed"
ResultJoin ==
    \A c \in Catalogs : known[c] # Unknown(c) =>
        /\ known[c].result.child = saved[c]
        /\ known[c].result = receipts[KeyOf(saved[c])]
ReconciledAnswer ==
    \A c \in Catalogs : pinned[c].result.verdict # "Absent" =>
        /\ pinned[c].rev <= CatalogRev(c)
        /\ pinned[c].result = receipts[KeyOf(saved[c])]
        /\ known[c] = Answer("reconcile", pinned[c].result)
ReplyBound == Cardinality(replies) <= 2
NoPartial == ~(recovered /\ Approved("control") /\ ~Approved("worker") /\ phase["worker"] = "held"
               /\ placement = "partial")
NoReplyLoss == lost = {}
NoRecovery == ~(hostCrash /\ recovered /\ Complete /\ placement = "placed")
=============================================================================
