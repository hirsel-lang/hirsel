-------------------------- MODULE TraceFleetAdmission -------------------------
EXTENDS FleetAdmission, TraceFleet

Children(plan) == <<plan["control"], plan["worker"]>>
Snapshot ==
    [parent |-> IF saved = Empty THEN 0 ELSE 1,
     receipt |-> <<receipts[<<"control", 1>>].receipt, receipts[<<"worker", 1>>].receipt>>,
     durable_effects |-> effects[<<"control", 1>>] + effects[<<"worker", 1>>],
     source |-> <<known["control"].source, known["worker"].source>>]

Query(c) ==
    LET q == pinned[c] IN
        Tagged("FixtureReceipt", <<Key(c), q.rev, q.result.verdict, q.result.receipt>>)

\* The fixture fixes the original request alias to 1 in each Catalog.
Parent ==
    \/ /\ Plan /\ active' = [c \in Catalogs |-> Child(c, 1, 1)]
       /\ Observed("FixturePlan", <<1>>, <<>>)
    \/ /\ Reviewed
       /\ Observed("Reviewed", <<1, 1, Children(active)>>, <<Tagged("FixtureParentPersisted", <<1>>)>>)
    \/ /\ CrashClient /\ Observed("FixtureCrash", <<1>>, <<>>)
    \/ /\ Resume /\ Observed("FixtureResume", <<1>>, <<>>)
    \/ /\ Reconcile
       /\ Observed("FixtureReconcile", <<1>>,
                   <<Query("control")', Query("worker")'>>)

ChildStep ==
    \/ \E c \in Catalogs :
        \/ \E x \in Attempts(active[c]) :
            /\ Admit(c, x)
            /\ Observed("FixtureAdmit", <<x>>, <<>>)
        \/ \E a \in Catalogs \cup {"hold", "conflict"} :
            /\ Decide(c, a)
            /\ Observed("FixtureApproval", <<Key(c), a>>,
                        <<Tagged(IF phase'[c] = "approved" THEN "Approved"
                                 ELSE receipts'[Key(c)].verdict, Key(c))>>)
        \/ /\ Commit(c, active[c])
           /\ Observed("FixtureCommit", Key(c), <<Tagged("Committed", <<Key(c), receipts'[Key(c)].receipt>>)>>)
    \/ \E r \in replies :
        \/ /\ LoseReply(r) /\ Observed("FixtureLostReply", KeyOf(r.child), <<>>)
        \/ /\ ChildResult(r)
           /\ Observed("ChildResult", <<r.child, r.verdict, r.receipt>>, <<>>)

TraceNext ==
    /\ Consume
    /\ Parent \/ ChildStep
    /\ Row.state = Snapshot'

TraceSpec == (Init /\ matched = 0) /\ [][TraceNext]_<<vars, matched>>
=============================================================================
