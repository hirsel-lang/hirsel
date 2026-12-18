-------------------------- MODULE TraceFleetTopology --------------------------
EXTENDS FleetTopology, TraceFleet

\* Two fixture correlations share the model's single reusable slot.
FixtureSwitchIntent == 1
FixtureWriteIntent == 2
Intent(r) == IF r.kind \in {"Written", "NoEffect"} THEN FixtureWriteIntent ELSE FixtureSwitchIntent

Path(id) == <<Peers, nonce, connectionGeneration, id, 1>>
Snapshot ==
    [bootNow |-> bootNow, firstSendBootNs |-> firstSendBootNs, revision |-> revision,
     deadline |-> deadline, floor |-> routeFloor["Reader"], transfer |-> transfer,
     connectionGeneration |-> connectionGeneration,
     pathId |-> IF selected = {} THEN "none" ELSE CHOOSE p \in selected : TRUE]

Authority ==
    \/ /\ Challenge
       /\ Observed("FixtureRefresh", <<bootNow>>, <<Tagged("Challenge", <<Q', firstSendBootNs'>>)>>)
    \/ \E v \in 1..2 :
        /\ BatchCommitted(v)
        /\ Observed("BatchCommitted", <<v>>, <<>>)
    \/ \E r \in delayed :
        /\ Confirmed(r)
        /\ Observed("Confirmed", <<r.q, r.revision>>, <<>>)
    \/ \E v \in 1..2 :
        /\ Withdraw("Reader", v)
        /\ Observed("Withdraw", <<"Reader", v>>, <<>>)

Network ==
    \/ /\ Connected
       /\ Observed("Connected", <<Peers, nonce, connectionGeneration'>>, <<>>)
    \/ /\ Nominated
       /\ Observed("Nominated", Path("direct"), <<>>)
    \/ /\ PathValidated
       /\ Observed("PathValidated", Path("direct"), <<>>)
    \/ /\ Queue("Reader")
       /\ Observed("FixtureSwitchQueued", <<FixtureSwitchIntent, Token("Reader", "direct")>>, <<>>)
    \/ \E r \in queued :
        IF r.kind = "pending"
        THEN /\ Switched(r.token) \/ SwitchRefused(r.token)
             /\ Observed("FixtureDrain", <<Intent(r), r.token>>,
                         <<Tagged(IF queued' = Result("Switched") THEN "Switched" ELSE "FixtureSwitchRefused",
                                  <<Intent(r)>>)>>)
        ELSE Observed("SendResult", <<Intent(r), r.kind>>, <<>>) /\ SendResult(r)
    \/ \E path \in selected :
        /\ WireWrite("Reader", path) \/ WriteRefused("Reader")
        /\ Observed("FixtureWriteGuard", <<FixtureWriteIntent, Token("Reader", path)>>,
                    <<Tagged(IF queued' = Result("Written") THEN "FixtureWireWrite" ELSE "FixtureNoEffect",
                             <<FixtureWriteIntent>>)>>)

TraceNext ==
    /\ Consume
    /\ Authority \/ Network
    /\ Row.state = Snapshot'

TraceSpec == (Init /\ matched = 0) /\ [][TraceNext]_<<vars, matched>>

\* Clock pairs are (whole seconds, nanoseconds). No batch or wire event
\* can be inferred from a local confirmation observation.
Seconds(t) == <<t, 0>>
RenewalRow ==
    IF matched < 10
    THEN LET q == matched + 1
             start == 10 * matched
         IN /\ Observed("Challenge", <<q, Seconds(start), Seconds(start + 9), 1, q>>, <<>>)
            /\ Row.state = Seconds(start + Lease)
            /\ IF matched = 0 THEN TRUE ELSE Row.event.value[3][1] < TraceLog[matched].state[1]
    ELSE /\ Observed("Expired", <<matched, matched + 1>>, <<>>)
         /\ Row.state = TraceLog[matched].state

StallRow ==
    CASE matched = 0 ->
        /\ Observed("Challenge", <<1, Seconds(0), Seconds(15), Seconds(29)>>, <<>>)
        /\ Row.state = Seconds(Lease)
    [] matched \in 1..3 ->
        LET boot == <<<<Lease - 1, 999999999>>, Seconds(Lease), <<Lease, 1>>>>[matched]
        IN /\ Observed("Sample", <<boot, <<0, 1000000>>>>, <<>>)
           /\ Row.state = IF boot[1] < Lease THEN TraceLog[1].state ELSE Seconds(0)
    [] matched \in 4..7 ->
        /\ Observed("Control", Seconds(matched - 3), <<>>)
        /\ Row.state = <<>>
    [] OTHER ->
        /\ Observed("SharedWriter", Seconds(5), <<>>)
        /\ Row.state = "ObserverLag"
        /\ \A i \in 6..8 : TraceLog[i].event.value[1] <= TraceLog[i-1].event.value[1] + 2
        /\ Row.event.value[1] <= TraceLog[8].event.value[1] + 2

RenewalsSpec == (Init /\ matched = 0) /\ [][Consume /\ RenewalRow /\ UNCHANGED vars]_<<vars, matched>>
StallSpec == (Init /\ matched = 0) /\ [][Consume /\ StallRow /\ UNCHANGED vars]_<<vars, matched>>
=============================================================================
