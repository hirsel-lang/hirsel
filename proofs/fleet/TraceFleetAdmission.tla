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

\* Alias tables are local to each capture. Only the CLI has a parent
\* publication, and only the Catalog can observe the read revision.
Binding(x) ==
    [catalog |-> x[1], requestId |-> x[2], operation |-> x[3],
     role |-> x[4], predecessor |-> x[5], digest |-> x[6]]

PublicationRow ==
    LET publication == TraceLog[1]
        a == publication.state[1]
        b == publication.state[2]
    IN CASE matched = 0 ->
           /\ Observed("Persisted", <<1, 2>>, <<>>)
           /\ Len(Row.state) = 2 /\ Len(a) = 7 /\ Len(b) = 7
           /\ a[1] = b[1] /\ a[2] # b[2] /\ a[7] # b[7]
           /\ \A x \in {a, b} : x[2] # publication.event.value[1]
       [] matched = 1 ->
           /\ Observed("Issued", Row.state, <<>>)
           /\ Row.state # publication.event.value[2]
       [] matched = 2 -> Observed("Begin", <<a[2], a[7]>>, <<>>) /\ Row.state = <<>>
       [] OTHER -> Observed("Resume", publication.state, <<>>) /\ Row.state = TRUE

PinnedRow ==
    LET original == TraceLog[1]
        child == Binding(original.state)
    IN CASE matched = 0 ->
           /\ Observed("Begin", Row.event.value, <<>>)
           /\ Len(Row.state) = 6
       [] matched = 1 ->
           /\ Observed("StackQuery", Row.event.value, <<>>)
           /\ Row.event.value # original.event.value
           /\ Row.state = KeyOf(child)
       [] matched = 2 ->
           LET pin == Row.event.value[2]
           IN /\ Observed("Reconciled", <<TraceLog[2].event.value, pin, pin>>, <<>>)
              /\ Row.state = <<original.state, "Committed", Row.state[3]>>
              /\ Row.state[3] > 0
       [] OTHER ->
           /\ Observed("Delivered", original.event.value, <<>>)
           /\ Row.state = TraceLog[3].state

PinRow ==
    IF matched = 0
    THEN Observed("Foreign", <<TRUE, Row.state>>, <<>>)
    ELSE Observed("Local", Row.event.value, <<>>) /\ Row.state = <<Row.event.value + 1, TRUE>>

WithdrawalRow ==
    IF matched = 0
    THEN Observed("Recovered", TRUE, <<>>) /\ Row.state = <<1, Row.state[2]>>
    ELSE /\ Observed("Revoked", TraceLog[1].state[2] + 1, <<>>)
         /\ Row.state = <<Row.event.value, 0>>

PublicationSpec == (Init /\ matched = 0) /\ [][Consume /\ PublicationRow /\ UNCHANGED vars]_<<vars, matched>>
PinnedSpec == (Init /\ matched = 0) /\ [][Consume /\ PinnedRow /\ UNCHANGED vars]_<<vars, matched>>
PinSpec == (Init /\ matched = 0) /\ [][Consume /\ PinRow /\ UNCHANGED vars]_<<vars, matched>>
WithdrawalSpec == (Init /\ matched = 0) /\ [][Consume /\ WithdrawalRow /\ UNCHANGED vars]_<<vars, matched>>

\* The first and second opens bracket retry. Client uncertainty and
\* the first open are independent observations after the lost reply.
RecoveredCallRow ==
    LET original == TraceLog[1].event.value
        prior == TraceLog[4]
        key == prior.event.value
    IN CASE matched = 0 ->
        /\ Observed("Committed", original, <<>>) /\ Row.state = 1
    [] matched \in 1..2 ->
        /\ Observed(IF matched = 1 THEN "Unsettled" ELSE "Expired", <<original,0>>, <<>>)
        /\ Row.state = <<TRUE,TRUE,TRUE>>
    [] matched = 3 ->
        /\ Observed("Reopen", <<key[1],original,key[3],key[4],key[5]>>, <<"RequestMismatch","Duplicate">>)
        /\ key[4] # key[5]
        /\ Row.state = <<2,1,TraceLog[1].state,Row.state[4],TRUE>>
    [] matched = 4 ->
        /\ Observed("Retry", TraceLog[3].event.value, <<>>) /\ Row.state = <<>>
    [] matched = 5 ->
        /\ Observed("Reopen", key, prior.actions) /\ Row.state = prior.state
    [] matched = 6 ->
        /\ Observed("Replied", original, <<>>) /\ Row.state = prior.state[1]
    [] OTHER ->
        /\ Observed("Unused", Row.event.value, <<>>) /\ Row.state = <<>>
        /\ Len(Row.event.value) = 2 /\ \A id \in 1..2 : Row.event.value[id] # original

RecoveredCallSpec == (Init /\ matched = 0) /\ [][Consume /\ RecoveredCallRow /\ UNCHANGED vars]_<<vars, matched>>
=============================================================================
