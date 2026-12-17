--------------------------- MODULE FleetAdmission ---------------------------
EXTENDS Naturals, FiniteSets
CONSTANT FreshOnResume
Catalogs == {"control", "worker"}
Requests == {1, 2}
Digests == {1, 2}
Keys == Catalogs \X Requests
Child(c, id) == [catalog |-> c, role |-> c, requestId |-> id,
                 operation |-> "admission", predecessor |-> 0, digest |-> 1]
Plans == {[c \in Catalogs |-> Child(c, ids[c])] : ids \in [Catalogs -> Requests]}
Empty == [c \in Catalogs |-> Child(c, 0)]

VARIABLES client, saved, active, operator, hostCrash, clientCrash, phase,
          receipts, effects, replies, lost, known, placed, wrongApproval, conflict, recovered
vars == <<client, saved, active, operator, hostCrash, clientCrash, phase,
          receipts, effects, replies, lost, known, placed, wrongApproval, conflict, recovered>>
durable == <<saved, receipts, effects, placed>>
Key(c) == <<c, active[c].requestId>>
Reply(c, outcome) == [key |-> Key(c), outcome |-> outcome]
Ready(c) == client = "running" /\ c \in operator /\ c \notin known

Init ==
    /\ client = "idle" /\ saved = Empty /\ active = Empty
    /\ operator = Catalogs /\ hostCrash = FALSE /\ clientCrash = FALSE
    /\ phase = [c \in Catalogs |-> "new"]
    /\ receipts = [k \in Keys |-> 0] /\ effects = [k \in Keys |-> 0]
    /\ replies = {} /\ lost = {} /\ known = {} /\ placed = FALSE
    /\ recovered = FALSE /\ wrongApproval = FALSE /\ conflict = FALSE

Plan ==
    /\ client = "idle"
    /\ client' = "planned" /\ active' \in Plans
    /\ UNCHANGED <<durable, operator, hostCrash, clientCrash, phase, replies, lost, known, wrongApproval, conflict, recovered>>

Reviewed ==
    /\ client = "planned"
    /\ saved' = active /\ client' = "running"
    /\ UNCHANGED <<active, operator, hostCrash, clientCrash, phase, receipts, effects,
                   replies, lost, known, placed, wrongApproval, conflict, recovered>>

Admit(c, d) ==
    /\ Cardinality(replies) < 2
    /\ Ready(c) /\ phase[c] \in {"new", "waiting"}
    /\ LET accept == d = active[c].digest /\ active[c].catalog = c
                     /\ receipts[Key(c)] \in {0, d}
       IN /\ phase' = [phase EXCEPT ![c] = IF accept THEN "admitted" ELSE @]
          /\ replies' = IF accept THEN replies ELSE replies \cup {Reply(c, "Conflict")}
          /\ conflict' = (conflict \/ (accept /\ (d # saved[c].digest \/ receipts[Key(c)] \notin {0, d})))
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, lost, known, wrongApproval, recovered>>

Decide(c, approval) ==
    /\ Cardinality(replies) < 2
    /\ Ready(c) /\ phase[c] = "admitted"
    /\ LET accept == approval = active[c].catalog /\ approval \in operator
       IN /\ phase' = [phase EXCEPT ![c] = IF accept THEN "approved" ELSE IF approval = "hold" THEN "held" ELSE @]
          /\ replies' = IF accept THEN replies ELSE replies \cup {Reply(c, "Refused")}
          /\ wrongApproval' = (wrongApproval \/ (accept /\ approval # saved[c].catalog))
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, lost, known, conflict, recovered>>

Commit(c) ==
    /\ Ready(c) /\ phase[c] = "approved"
    /\ Cardinality(replies) < 2
    /\ LET k == Key(c)
       IN /\ receipts[k] \in {0, active[c].digest}
          /\ effects' = [effects EXCEPT ![k] = IF receipts[k] = 0 THEN @ + 1 ELSE @]
          /\ receipts' = [receipts EXCEPT ![k] = active[c].digest]
          /\ replies' = replies \cup {Reply(c, "Committed")}
    /\ phase' = [phase EXCEPT ![c] = "waiting"]
    /\ UNCHANGED <<client, active, saved, operator, hostCrash, clientCrash, lost, known, placed, wrongApproval, conflict, recovered>>

ChildResult(r) ==
    /\ r \in replies /\ client = "running"
    /\ known' = IF r.outcome = "Committed" /\ r.key = Key(r.key[1])
                THEN known \cup {r.key[1]} ELSE known
    /\ replies' = replies \ {r}
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, phase, lost, wrongApproval, conflict, recovered>>

LoseReply(r) ==
    /\ r \in replies
    /\ replies' = replies \ {r}
    /\ lost' = IF r.outcome = "Committed" THEN lost \cup {r.key[1]} ELSE lost
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, phase, known, wrongApproval, conflict, recovered>>

CrashClient ==
    /\ client = "running" /\ ~clientCrash
    /\ clientCrash' = TRUE /\ client' = "down" /\ active' = Empty /\ known' = {}
    /\ UNCHANGED <<durable, operator, hostCrash, phase, replies, lost, wrongApproval, conflict, recovered>>

CrashHost(c) ==
    /\ ~hostCrash /\ client \in {"running", "down", "recovering"}
    /\ hostCrash' = TRUE /\ phase' = [phase EXCEPT ![c] = "new"]
    /\ replies' = {r \in replies : r.key[1] # c}
    /\ UNCHANGED <<client, active, durable, operator, clientCrash, lost, known, wrongApproval, conflict, recovered>>

Resume ==
    /\ client = "down"
    /\ client' = "recovering"
    /\ active' = [c \in Catalogs |-> IF FreshOnResume /\ c \in lost THEN Child(c, 3 - saved[c].requestId) ELSE saved[c]]
    /\ UNCHANGED <<durable, operator, hostCrash, clientCrash, phase, replies, lost, known, wrongApproval, conflict, recovered>>

Reconcile ==
    /\ client \in {"recovering", "running"}
    /\ client' = "running"
    /\ known' = known \cup {c \in operator : receipts[Key(c)] = active[c].digest}
    /\ recovered' = (recovered \/ (client = "recovering" /\ "control" \in lost
                                    /\ "control" \in known' /\ active["control"] = saved["control"]))
    /\ phase' = [c \in Catalogs |-> IF client = "recovering" THEN "new" ELSE phase[c]]
    /\ UNCHANGED <<active, durable, operator, hostCrash, clientCrash, replies, lost, wrongApproval, conflict>>

PrincipalWithdrawn(c) ==
    /\ c \in operator /\ operator' = operator \ {c}
    /\ UNCHANGED <<client, active, durable, hostCrash, clientCrash, phase, replies, lost, known, wrongApproval, conflict, recovered>>

AssignmentRefused ==
    /\ client = "running" /\ known # Catalogs /\ Cardinality(replies) < 2
    /\ replies' = replies \cup {Reply("control", "PlacementBlocked")}
    /\ UNCHANGED <<client, active, durable, operator, hostCrash, clientCrash, phase,
                   lost, known, wrongApproval, conflict, recovered>>

AssignmentCommitted ==
    /\ client = "running" /\ known = Catalogs /\ "control" \in operator
    /\ placed' = TRUE
    /\ UNCHANGED <<client, saved, active, operator, hostCrash, clientCrash, phase,
                   receipts, effects, replies, lost, known, wrongApproval, conflict, recovered>>

Next ==
    \/ Plan \/ Reviewed \/ CrashClient \/ Resume \/ Reconcile \/ AssignmentCommitted \/ AssignmentRefused
    \/ \E c \in Catalogs :
        \/ (\E d \in Digests : Admit(c, d)) \/ (\E a \in Catalogs \cup {"hold"} : Decide(c, a))
        \/ Commit(c) \/ PrincipalWithdrawn(c) \/ CrashHost(c)
    \/ \E r \in replies : ChildResult(r) \/ LoseReply(r)
Spec == Init /\ [][Next]_vars

PrincipalScope == ~wrongApproval
NoConflict == ~conflict /\ \A k \in Keys : receipts[k] # 0 => receipts[k] = saved[k[1]].digest
OneLogicalChild == \A c \in Catalogs : effects[<<c,1>>] + effects[<<c,2>>] <= 1
NoMissingChild ==
    placed => /\ saved \in Plans
              /\ \A c \in Catalogs : receipts[<<c, saved[c].requestId>>] = saved[c].digest
ReplyBound == Cardinality(replies) <= 2
NoPartial == ~(recovered /\ known = {"control"} /\ phase["worker"] = "held" /\ ~placed
               /\ Reply("control", "PlacementBlocked") \in replies)
NoReplyLoss == lost = {}
NoRecovery == ~(hostCrash /\ recovered /\ known = Catalogs /\ placed)
=============================================================================
