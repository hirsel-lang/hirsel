--------------------------- MODULE TraceFleetIssuer ---------------------------
EXTENDS FleetIssuer, TraceFleet

\* One election attempt, one batch. The singleton challenge aliases its digest.
BatchId == <<controllerEpoch, snapshotVersion, <<challenge>>>>
Snapshot ==
    [epoch |-> head.epoch, progress |-> head.progress, version |-> head.version,
     role |-> role[2], ticket |-> ticket, durable_effects |-> IF durableBatch THEN 1 ELSE 0,
     decision |-> batch]

HeadStep ==
    /\ UNCHANGED <<local, store>>
    /\ \/ /\ Observe(2, TRUE)
          /\ Observed("FixtureObserve", <<2, head.epoch, head.progress>>, <<>>)
       \/ /\ Claim(2)
          /\ Observed("FixtureClaim", <<2, head.version>>, <<>>)
       \/ \E m \in net :
           /\ Apply(m)
           /\ Observed("FixtureConditionalHead", <<m.kind, m.from, m.if_match>>,
                       IF head' = head THEN <<Tagged("Refused", <<>>)>> ELSE <<Tagged("Committed", <<head'.version>>)>>)
       \/ \E r \in replies :
           /\ r.kind = "adopt" /\ Deliver(r)
           /\ Observed("FixtureElectionReply", <<r.to, r.ok, r.version>>, <<>>)

BatchStep ==
    \/ \E c \in Ctrls :
        /\ Challenge(c)
        /\ Observed("Challenge", <<challenge', firstSendBootNs'>>, <<Tagged("FixtureBatch", BatchId')>>)
    \/ \E r \in replies :
        /\ BatchResult(r)
        /\ Observed("BatchResult", <<BatchId, CASE batch' = "ambiguous" -> "Unknown"
                                                [] batch' = "refused" -> "Refused"
                                                [] OTHER -> "Committed", ticket', "Unattempted">>, <<>>)
    \/ /\ BatchCommitted
       /\ Observed("FixtureDurability", <<ticket, "Durable">>, <<Tagged("BatchCommitted", <<BatchId, ticket>>)>>)
    \/ /\ DurabilityUnknown
       /\ Observed("FixtureDurability", <<ticket, "Unknown">>, <<>>)
    \/ /\ AttemptDelivery
       /\ Observed("FixtureReleaseGuard", BatchId,
                   IF issued' THEN <<Tagged("AttemptDelivery", <<controllerEpoch, snapshotVersion, challenge, challenge>>)>>
                   ELSE <<Tagged("FixtureNoEffect", BatchId)>>)
    \/ /\ Confirmed
       /\ Observed("Confirmed", <<challenge, controllerEpoch, snapshotVersion>>, <<>>)

TraceNext ==
    /\ Consume
    /\ HeadStep \/ BatchStep
    /\ Row.state = Snapshot'

TraceSpec == (IssuerInit /\ matched = 0) /\ [][TraceNext]_<<allVars, matched>>
=============================================================================
