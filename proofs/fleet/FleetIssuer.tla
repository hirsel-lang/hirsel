----------------------------- MODULE FleetIssuer -----------------------------
EXTENDS FleetControl
CONSTANT Fault

\* One challenger, one batch. Only a beat carries the challenge. Thus the
\* actual applied beat in the control log identifies the committed batch.
VARIABLES challenge, controllerEpoch, routeFloor, connectionGeneration,
          firstSendBootNs, bootNow, batch, snapshotVersion, ticket, durableBatch, issued, confirmed,
          lineage, durableValue, volatileValue, ack, readback, replayed, staleWrite
local == <<challenge, controllerEpoch, routeFloor, connectionGeneration,
           firstSendBootNs, bootNow, batch, snapshotVersion, ticket, durableBatch, issued, confirmed>>
store == <<lineage, durableValue, volatileValue, ack, readback, replayed, staleWrite>>
allVars == <<vars, local, store>>

IssuerInit ==
    /\ Init
    /\ challenge = 0 /\ controllerEpoch = 0 /\ routeFloor = 0 /\ connectionGeneration = 1
    /\ firstSendBootNs = 0 /\ bootNow = 0 /\ batch = "empty" /\ snapshotVersion = 0 /\ ticket = 0
    /\ durableBatch = FALSE /\ issued = FALSE /\ confirmed = FALSE
    /\ lineage = <<"A">> /\ durableValue = 174 /\ volatileValue = 0
    /\ ack = FALSE /\ readback = 0 /\ replayed = FALSE /\ staleWrite = "none"

Challenge(c) ==
    /\ batch = "empty" /\ role[c] = "lead" /\ head.epoch = mine[c].epoch
    /\ bootNow = 0
    /\ Beat(c)
    /\ challenge' = 1 /\ firstSendBootNs' = bootNow /\ controllerEpoch' = mine[c].epoch
    /\ batch' = "sent" /\ snapshotVersion' = head.version
    /\ UNCHANGED <<bootNow, routeFloor, connectionGeneration, ticket, durableBatch, issued, confirmed, store>>

Election ==
    /\ \/ Observe(2, TRUE) \/ Claim(2)
       \/ \E m \in net : Apply(m)
       \/ \E r \in replies : r.kind = "adopt" /\ Deliver(r)
    /\ UNCHANGED <<local, store>>

BatchResult(r) ==
    /\ r.kind = "beat" /\ batch = "sent"
    /\ \/ /\ Deliver(r)
          /\ batch' = IF r.ok THEN "committed" ELSE "refused"
          /\ ticket' = r.version
       \/ /\ LoseReply(r)
          /\ batch' = "ambiguous" /\ ticket' = 0
    /\ UNCHANGED <<challenge, controllerEpoch, routeFloor, connectionGeneration,
                   bootNow, firstSendBootNs, snapshotVersion, durableBatch, issued, confirmed, store>>

BatchCommitted ==
    /\ batch = "committed" /\ ticket # 0
    /\ batch' = "durable" /\ durableBatch' = TRUE
    /\ UNCHANGED <<vars, challenge, controllerEpoch, routeFloor, connectionGeneration,
                   bootNow, firstSendBootNs, snapshotVersion, ticket, issued, confirmed, store>>

DurabilityUnknown ==
    /\ batch = "committed" /\ batch' = "unproven"
    /\ UNCHANGED <<vars, challenge, controllerEpoch, routeFloor, connectionGeneration,
                   bootNow, firstSendBootNs, snapshotVersion, ticket, issued, durableBatch, confirmed, store>>

\* An attempted release can be refused locally. Only an emitted reply
\* creates a later Confirmed event at the challenger.
AttemptDelivery ==
    /\ batch \in {"refused", "durable", "ambiguous", "unproven"}
    /\ issued' = (batch = "durable" \/ (Fault = "cached" /\ batch = "refused"))
    /\ batch' = IF issued' THEN "sentReply" ELSE IF batch = "refused" THEN "blocked" ELSE "unknown"
    /\ UNCHANGED <<vars, challenge, controllerEpoch, routeFloor, connectionGeneration,
                   bootNow, firstSendBootNs, snapshotVersion, ticket, durableBatch, confirmed, store>>

Confirmed ==
    /\ batch = "sentReply"
    /\ confirmed' = (routeFloor < 1 /\ bootNow < firstSendBootNs + 3)
    /\ batch' = IF ~confirmed' THEN "discarded"
                ELSE IF head.epoch > controllerEpoch THEN "lateReply" ELSE "accepted"
    /\ UNCHANGED <<vars, challenge, controllerEpoch, routeFloor, connectionGeneration,
                   bootNow, firstSendBootNs, snapshotVersion, ticket, durableBatch, issued, store>>

LocalEvent ==
    /\ \/ /\ bootNow < 4 /\ bootNow' = bootNow + 1
          /\ UNCHANGED <<routeFloor, connectionGeneration>>
       \/ /\ routeFloor' = 1 /\ UNCHANGED <<bootNow, connectionGeneration>>
       \/ /\ connectionGeneration' = 2 /\ UNCHANGED <<bootNow, routeFloor>>
    /\ confirmed' = (confirmed /\ bootNow' < firstSendBootNs + 3 /\ routeFloor' = 0)
    /\ UNCHANGED <<vars, challenge, controllerEpoch, firstSendBootNs, batch, snapshotVersion, ticket, durableBatch, issued, store>>

\* Separate Place register. Only a permit matching the exact predecessor
\* changes the writer. A control takeover never installs a Place writer.
Permit ==
    /\ lineage = <<"A">>
    /\ lineage' = Append(lineage, "B")
    /\ UNCHANGED <<durableValue, volatileValue, ack, readback, replayed, staleWrite>>

Replay ==
    /\ head.epoch = 2 /\ Len(lineage) = 2 /\ ~replayed
    /\ replayed' = TRUE
    /\ lineage' = IF Fault = "replay" \/ lineage = <<"A">> THEN Append(lineage, "B") ELSE lineage
    /\ UNCHANGED <<durableValue, volatileValue, ack, readback, staleWrite>>

Write(source) ==
    /\ lineage = <<"A","B">> /\ ~ack
    /\ LET ok == source = lineage[Len(lineage)] \/ Fault = "stale"
       IN volatileValue' = IF ok THEN (IF source = "B" THEN 175 ELSE 999) ELSE volatileValue
    /\ staleWrite' = IF source = "A" /\ Fault # "stale" THEN "refused" ELSE staleWrite
    /\ UNCHANGED <<lineage, durableValue, ack, readback, replayed>>

WriteResult ==
    /\ staleWrite = "refused" /\ staleWrite' = "none"
    /\ UNCHANGED <<lineage, volatileValue, durableValue, ack, readback, replayed>>

Barrier ==
    /\ volatileValue # 0 /\ ~ack
    /\ durableValue' = volatileValue
    /\ UNCHANGED <<lineage, volatileValue, ack, readback, replayed>>
    /\ staleWrite' = IF volatileValue = 999 THEN "applied" ELSE staleWrite

Acknowledge ==
    /\ volatileValue = 175 /\ (durableValue = 175 \/ Fault = "early")
    /\ ack' = TRUE
    /\ UNCHANGED <<lineage, volatileValue, durableValue, readback, replayed, staleWrite>>

GuestLoss ==
    /\ ack /\ volatileValue # 0
    /\ volatileValue' = 0
    /\ UNCHANGED <<lineage, durableValue, ack, readback, replayed, staleWrite>>

Recover ==
    /\ ack /\ volatileValue = 0 /\ lineage = <<"A","B">>
    /\ lineage' = Append(lineage, "C") /\ readback' = durableValue
    /\ UNCHANGED <<durableValue, volatileValue, ack, replayed, staleWrite>>

Advance ==
    /\ lineage = <<"A","B","C">> /\ readback = 175
    /\ durableValue' = 176
    /\ UNCHANGED <<lineage, volatileValue, ack, readback, replayed, staleWrite>>

IssuerNext ==
    \/ Election \/ LocalEvent \/ BatchCommitted \/ DurabilityUnknown \/ AttemptDelivery \/ Confirmed
    \/ \E c \in Ctrls : Challenge(c)
    \/ \E r \in replies : BatchResult(r)
    \/ /\ UNCHANGED <<vars, local>>
       /\ \/ Permit \/ Replay \/ WriteResult \/ Barrier \/ Acknowledge \/ GuestLoss \/ Recover \/ Advance
          \/ \E source \in {"A", "B"} : Write(source)
IssuerSpec == IssuerInit /\ [][IssuerNext]_allVars

FencedIssuance ==
    issued => /\ durableBatch /\ ticket = snapshotVersion + 1 /\ ticket \in DOMAIN log /\ log[ticket].kind = "beat"
              /\ log[ticket].epoch = controllerEpoch /\ challenge = 1
WithinWindow == confirmed => issued /\ bootNow < firstSendBootNs + 3 /\ routeFloor = 0
HeadLineage == lineage \in {<<"A">>, <<"A","B">>, <<"A","B","C">>}
StaleSourceFenced == staleWrite # "applied" /\ durableValue # 999
AckSurvivesLoss == readback # 0 => readback = 175 /\ durableValue \in {175, 176}
NoBlockedIssuer == ~(batch = "blocked" /\ role[1] = "exited" /\ head.epoch = 2
                      /\ controllerEpoch = 1 /\ ~issued /\ ~(\E i \in DOMAIN log : log[i].kind = "beat"))
NoSuccessor == ~(confirmed /\ controllerEpoch = 2 /\ head.epoch = 2)
NoLateApproval == ~(confirmed /\ batch = "lateReply" /\ controllerEpoch = 1 /\ head.epoch = 2 /\ bootNow > firstSendBootNs)
NoRecoveredValue == ~(replayed /\ readback = 175 /\ durableValue = 176)
=============================================================================
