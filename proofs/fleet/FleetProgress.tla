---------------------------- MODULE FleetProgress ----------------------------
EXTENDS Naturals, Sequences
CONSTANT Work

\* One recurrent demand per instance. The safety worlds check these
\* milestones separately. A round never reuses a previous round's evidence.
Topology == <<"Challenge", "BatchCommitted", "Confirmed", "Connected", "PathValidated">>
Admission == <<"Reviewed", "ControlReceipt", "WorkerReceipt", "AssignmentCommitted">>
Evidence == <<"Arm", "Leg", "ProbeResult">>
Issuer == <<"Challenge", "Beat", "Apply", "BatchCommitted">>

VARIABLES stable, remaining, completed, outcome
vars == <<stable, remaining, completed, outcome>>
Pending == outcome = "Pending"
Resolved == outcome \in {"Ready", "NoPermittedPath", "OutcomeUnknown", "Deadline"}
UsableResult ==
    CASE Work = Topology -> {"Confirmed", "Connected", "PathValidated"} \subseteq completed
      [] Work = Admission -> {"ControlReceipt", "WorkerReceipt", "AssignmentCommitted"} \subseteq completed
      [] Work = Evidence -> {"Leg", "ProbeResult"} \subseteq completed
      [] Work = Issuer -> {"Challenge", "Apply", "BatchCommitted"} \subseteq completed

Init ==
    /\ stable = FALSE /\ remaining = 0 /\ completed = {} /\ outcome = "Idle"

\* Stable authority, approved capacity, controller and bucket service persist.
Stabilize ==
    /\ ~stable /\ stable' = TRUE
    /\ UNCHANGED <<remaining, completed, outcome>>

Demand ==
    /\ ~Pending
    /\ remaining' = 3 /\ completed' = {} /\ outcome' = "Pending"
    /\ UNCHANGED stable

Timer ==
    /\ Pending
    /\ remaining' = remaining - 1
    /\ outcome' = IF remaining = 1 THEN "Deadline" ELSE outcome
    /\ UNCHANGED <<completed, stable>>

Fault ==
    /\ ~stable /\ Pending
    /\ outcome' = IF completed = {} THEN "NoPermittedPath" ELSE "OutcomeUnknown"
    /\ UNCHANGED <<remaining, completed, stable>>

Service(i) ==
    /\ Pending /\ Work[i] \notin completed
    /\ IF i = 1 THEN TRUE ELSE Work[i-1] \in completed
    /\ completed' = completed \cup {Work[i]}
    /\ UNCHANGED <<remaining, outcome, stable>>

Deliver ==
    /\ Pending /\ Work[Len(Work)] \in completed
    /\ outcome' = IF UsableResult THEN "Ready" ELSE "OutcomeUnknown"
    /\ UNCHANGED <<remaining, completed, stable>>

Next == Stabilize \/ Demand \/ Timer \/ Fault \/ Deliver \/ \E i \in DOMAIN Work : Service(i)

\* Deadlines can interrupt every attempt. Fairness must cover work enabled
\* repeatedly across retries, even when never continuously enabled.
Scheduled ==
    /\ Init /\ [][Next]_vars
    /\ WF_vars(Stabilize) /\ WF_vars(Demand) /\ WF_vars(Timer)
    /\ \A i \in DOMAIN Work : SF_vars(Service(i))
Progress == Scheduled /\ SF_vars(Deliver)
Resolves == Pending ~> Resolved
Usable == stable ~> (outcome = "Ready" /\ UsableResult /\ remaining > 0)
=============================================================================
