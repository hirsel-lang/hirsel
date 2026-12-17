-------------------------- MODULE TraceFleetAdmission -------------------------
EXTENDS FleetAdmission, TraceFleet

Children(plan) == <<plan["control"], plan["worker"]>>
Snapshot ==
    [parent |-> IF saved = Empty THEN 0 ELSE 1,
     receipt |-> <<receipts[<<"control", 1>>], receipts[<<"worker", 1>>]>>,
     durable_effects |-> effects[<<"control", 1>>] + effects[<<"worker", 1>>],
     reconciled |-> <<"control" \in known, "worker" \in known>>]

\* The fixture fixes the original request alias to 1 in each Catalog.
Parent ==
    \/ /\ Plan /\ active' = [c \in Catalogs |-> Child(c, 1)]
       /\ Observed("FixturePlan", <<1>>, <<>>)
    \/ /\ Reviewed
       /\ Observed("Reviewed", <<1, 1, Children(active)>>, <<Tagged("FixtureParentPersisted", <<1>>)>>)
    \/ /\ CrashClient /\ Observed("FixtureCrash", <<1>>, <<>>)
    \/ /\ Resume /\ Observed("FixtureResume", <<1>>, <<>>)
    \/ /\ Reconcile
       /\ Observed("FixtureReconcile", <<1>>,
                   <<Tagged("FixtureReceipt", <<Key("control"), receipts[Key("control")]>>),
                     Tagged("FixtureReceipt", <<Key("worker"), receipts[Key("worker")]>>)>>)

ChildStep ==
    \/ \E c \in Catalogs :
        \/ /\ Admit(c, 1)
           /\ Observed("FixtureAdmit", <<active[c]>>, <<>>)
        \/ \E a \in Catalogs \cup {"hold"} :
            /\ Decide(c, a)
            /\ Observed("FixtureApproval", <<Key(c), a>>,
                        <<Tagged(IF phase'[c] = "approved" THEN "Approved" ELSE "Refused", Key(c))>>)
        \/ /\ Commit(c)
           /\ Observed("FixtureCommit", Key(c), <<Tagged("Committed", <<Key(c), receipts'[Key(c)]>>)>>)
    \/ \E r \in replies :
        \/ /\ LoseReply(r) /\ Observed("FixtureLostReply", r.key, <<>>)
        \/ /\ ChildResult(r)
           /\ Observed("ChildResult", <<saved[r.key[1]], r.outcome, receipts[r.key]>>, <<>>)

TraceNext ==
    /\ Consume
    /\ Parent \/ ChildStep
    /\ Row.state = Snapshot'

TraceSpec == (Init /\ matched = 0) /\ [][TraceNext]_<<vars, matched>>
=============================================================================
