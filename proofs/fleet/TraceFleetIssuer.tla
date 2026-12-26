--------------------------- MODULE TraceFleetIssuer ---------------------------
EXTENDS FleetIssuer, TraceFleet

\* This observation does not expose a conditional head action. Unknown
\* forbids a signature without implying refusal or an attempted barrier.
TakeoverRow ==
    CASE matched < 6 ->
        LET q == (matched \div 2) + 1
        IN IF matched % 2 = 0
           THEN /\ Observed("Digest", q, <<>>)
                /\ \A i \in 1..(q-1) : Row.state # TraceLog[2*i-1].state
           ELSE LET epoch == IF q = 3 THEN 2 ELSE 1
                    alias == TraceLog[matched].event.value
                IN /\ Observed("BatchResult", <<epoch, 4 + q, q, alias>>, <<IF q = 2 THEN 0 ELSE 1>>)
                   /\ Row.state = IF q = 2 THEN <<"Unknown", "Unobserved">>
                                  ELSE <<IF q = 1 THEN "Committed(6)" ELSE "Committed(8)", "Durable">>
    [] matched \in 6..7 ->
        LET n == matched - 5
        IN /\ Observed("Recovered", 17, <<<<n, n>>>>)
           /\ Row.state = <<>>
    [] OTHER ->
        LET healthy == matched - 8
        IN /\ Observed("Latch", <<6 * healthy, 0>>, <<>>)
           /\ Row.state = <<healthy, IF healthy < 2 THEN "true" ELSE "false">>

TenureRow ==
    CASE matched = 0 ->
        /\ Observed("TenureChanged", <<Row.event.value[1], 17>>, <<>>)
        /\ Row.state = <<1, Row.state[2], <<>>>>
    [] matched = 1 -> Observed("Lost", 12, <<>>) /\ Row.state = 42
    [] matched = 2 ->
        LET prior == TraceLog[1]
        IN /\ Observed("TenureChanged", prior.event.value, <<>>)
           /\ Row.state = <<prior.state[1] + 1, Row.state[2], <<TraceLog[2].state>>>>
           /\ Row.state[2] # prior.state[2]
    [] OTHER -> Observed("Refusals", <<>>, <<"Superseded", "Fenced">>) /\ Row.state = <<>>

TakeoverSpec == (IssuerInit /\ matched = 0) /\ [][Consume /\ TakeoverRow /\ UNCHANGED allVars]_<<allVars, matched>>
TenureSpec == (IssuerInit /\ matched = 0) /\ [][Consume /\ TenureRow /\ UNCHANGED allVars]_<<allVars, matched>>

\* Dates are measured from dispatch in virtual milliseconds. The old
\* snapshot is still admissible at release, but not at the later query.
SlowHeadRow ==
    LET first == TraceLog[1]
        branchId == first.state[1]
        prior == first.state[3]
        current == prior + 1
        query == TraceLog[4].event.value[1]
        bound == 100
    IN CASE matched = 0 ->
        /\ Observed("Get", 0, <<>>)
        /\ first.state = <<branchId,1,3>>
    [] matched = 1 ->
        /\ Observed("Put", 40, <<>>)
        /\ Row.state = <<branchId,current>>
    [] matched = 2 ->
        LET age == Row.event.value - first.event.value
        IN /\ Observed("Release", 80, <<"Serve",age>>)
           /\ age <= bound /\ Row.state = <<branchId,prior>>
    [] matched = 3 ->
        /\ Observed("Bounded", <<150,bound,0>>, <<"Behind">>)
        /\ TraceLog[2].event.value < query-bound
        /\ query-bound < TraceLog[3].event.value
        /\ Row.state = TraceLog[3].state
    [] OTHER ->
        /\ Observed("Get", query, <<"Serve",Row.actions[2]>>)
        /\ Row.actions[2] \in 0..bound /\ Row.state = <<branchId,current>>

SlowHeadSpec == (IssuerInit /\ matched = 0) /\ [][Consume /\ SlowHeadRow /\ UNCHANGED allVars]_<<allVars, matched>>
=============================================================================
