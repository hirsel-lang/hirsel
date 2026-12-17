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
=============================================================================
