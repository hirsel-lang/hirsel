---------------------------- MODULE FleetTopology ----------------------------
EXTENDS Naturals, FiniteSets
CONSTANTS Purposes, Lease, EndTime, Fault
Peers == <<1, 2>>
Paths == {"relay", "direct"}
Zero == [p \in Purposes |-> 0]

\* One ordered peer context. The pinned participants and Store tenure are
\* fixed. The challenger uses only its own suspend-inclusive boot clock.
VARIABLES bootNow, nonce, challenge, firstSendBootNs, pending, delayed,
          revision, deadline, original, routeFloor, transfer,
          connectionGeneration, authenticated, selected, candidate, queued,
          history, badUse, forgotten, collateral

clock == <<bootNow, nonce, challenge, firstSendBootNs, pending, delayed>>
rights == <<revision, deadline, original, routeFloor, transfer>>
link == <<connectionGeneration, authenticated, selected, candidate, queued>>
audit == <<history, badUse, forgotten, collateral>>
vars == <<clock, rights, link, audit>>

Q == <<Peers[1], nonce, challenge>>
Response(v) == [q |-> Q, revision |-> v, firstSend |-> firstSendBootNs, transfer |-> transfer]
Token(p, path) == [peers |-> Peers, nonce |-> nonce, connection |-> connectionGeneration,
             pathId |-> path, pathGeneration |-> 1, transfer |-> transfer,
             purpose |-> p, routeEpoch |-> revision, tenure |-> 1]
Granted(p) == p \in Purposes /\ revision > routeFloor[p] /\ bootNow < deadline
Live(p) == Granted(p) /\ authenticated /\ selected # {}
Current(t) ==
    /\ t.peers = Peers /\ t.nonce = nonce /\ authenticated
    /\ t.connection = connectionGeneration /\ t.transfer = transfer
    /\ t.pathId \in Paths /\ t.pathGeneration = 1
    /\ t.tenure = 1 /\ t.purpose \in Purposes
    /\ revision = t.routeEpoch /\ t.routeEpoch > routeFloor[t.purpose]
    /\ bootNow < original + Lease /\ bootNow < deadline

Init ==
    /\ bootNow = 0 /\ nonce = 1 /\ challenge = 0 /\ firstSendBootNs = 0
    /\ pending = FALSE /\ delayed = {}
    /\ revision = 0 /\ deadline = 0 /\ original = 0 /\ routeFloor = Zero /\ transfer = 1
    /\ connectionGeneration = 0 /\ authenticated = FALSE /\ selected = {}
    /\ candidate = "none" /\ queued = {}
    /\ history = "initial" /\ badUse = FALSE /\ forgotten = FALSE /\ collateral = FALSE

Challenge ==
    /\ challenge < 2
    /\ IF challenge = 0 THEN TRUE ELSE bootNow >= firstSendBootNs + (IF pending THEN Lease ELSE 1)
    /\ challenge' = challenge + 1 /\ firstSendBootNs' = bootNow /\ pending' = TRUE
    /\ UNCHANGED <<bootNow, nonce, delayed, rights, link, audit>>

Retry ==
    /\ pending /\ bootNow > firstSendBootNs /\ bootNow < firstSendBootNs + Lease
    /\ firstSendBootNs' = IF Fault = "retry" THEN bootNow ELSE firstSendBootNs
    /\ UNCHANGED <<bootNow, nonce, challenge, pending, delayed, rights, link, audit>>

BatchCommitted(v) ==
    /\ pending /\ delayed = {} /\ bootNow < firstSendBootNs + Lease
    /\ delayed' = {Response(v)}
    /\ UNCHANGED <<bootNow, nonce, challenge, firstSendBootNs, pending, rights, link, audit>>

\* One network slot. A delayed duplicate can survive a new challenge or boot.
Confirmed(r) ==
    /\ r \in delayed
    /\ deadline = 0 \/ bootNow < deadline
    /\ LET accept == pending /\ r.transfer = transfer /\ r.revision >= revision
                     /\ (r.q = Q \/ (Fault = "reuse" /\ r.q[2] = nonce)) /\ bootNow < firstSendBootNs + Lease
       IN /\ pending' = IF accept THEN FALSE ELSE pending
          /\ revision' = IF accept THEN r.revision ELSE revision
          /\ deadline' = IF accept THEN (IF Fault = "receipt" THEN bootNow ELSE firstSendBootNs) + Lease
                         ELSE deadline
          /\ original' = IF accept THEN r.firstSend ELSE original
          /\ history' = IF ~accept THEN history
                        ELSE IF history = "expired" THEN "recovered"
                        ELSE IF authenticated /\ bootNow < deadline /\ firstSendBootNs > original
                             THEN "renewed" ELSE "installed"
          /\ badUse' = (badUse \/ (accept /\ r.q # Q))
    /\ delayed' \in {{}, delayed}
    /\ UNCHANGED <<bootNow, nonce, challenge, firstSendBootNs, routeFloor, transfer, link, forgotten, collateral>>

DropReply ==
    /\ delayed # {} /\ delayed' = {}
    /\ UNCHANGED <<bootNow, nonce, challenge, firstSendBootNs, pending, rights, link, audit>>

Suspend ==
    /\ challenge > 0 /\ bootNow < EndTime /\ bootNow' = bootNow + 1
    /\ UNCHANGED <<nonce, challenge, firstSendBootNs, pending, delayed, rights, link, audit>>

Expired ==
    /\ deadline > 0 /\ bootNow >= deadline
    /\ deadline' = 0 /\ authenticated' = FALSE /\ selected' = {} /\ candidate' = "none"
    /\ history' = IF authenticated THEN "expired" ELSE history
    /\ UNCHANGED <<clock, revision, original, routeFloor, transfer, connectionGeneration,
                   queued, badUse, forgotten, collateral>>

Transfer ==
    /\ transfer = 1 /\ transfer' = 2 /\ challenge > 0
    /\ deadline' = 0 /\ pending' = FALSE
    /\ UNCHANGED <<bootNow, nonce, challenge, firstSendBootNs, delayed, revision, original, routeFloor,
                   link, audit>>

Restart ==
    /\ nonce = 1 /\ nonce' = 2 /\ challenge' = 0 /\ pending' = FALSE /\ firstSendBootNs' = 0
    /\ deadline' = 0 /\ original' = 0
    /\ authenticated' = FALSE /\ selected' = {} /\ candidate' = "none"
    /\ history' = "initial"
    /\ UNCHANGED <<bootNow, delayed, revision, routeFloor, transfer, connectionGeneration, queued, badUse, forgotten, collateral>>

Withdraw(p, v) ==
    /\ v > routeFloor[p]
    /\ v = revision \/ (\E r \in delayed : r.revision = v)
    /\ routeFloor' = [routeFloor EXCEPT ![p] = v]
    /\ UNCHANGED <<clock, revision, deadline, original, transfer, link, history, badUse, forgotten>>
    /\ collateral' = (collateral \/ (\E other \in Purposes \ {p} : Live(other) /\ ~Live(other)'))

Connected ==
    /\ ~authenticated /\ connectionGeneration < 2 /\ \E p \in Purposes : Granted(p)
    /\ connectionGeneration' = connectionGeneration + 1 /\ authenticated' = TRUE
    /\ selected' = {"relay"} /\ candidate' = "none"
    /\ UNCHANGED <<clock, rights, queued, audit>>

Nominated ==
    /\ candidate = "none" /\ selected = {"relay"} /\ \E p \in Purposes : Live(p)
    /\ candidate' = "nominated"
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, queued, audit>>

PathValidated ==
    /\ candidate = "nominated" /\ candidate' = "validated"
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, queued, audit>>

\* Slot 1 is the only outstanding intent. The trace owns its opaque
\* correlation ID. Releasing the slot cannot repeat the observed effect.
Result(kind) == {[kind |-> kind, intentId |-> 1, token |-> 0]}
Queue(p) ==
    /\ candidate = "validated" /\ Live(p) /\ queued = {}
    /\ queued' = {[kind |-> "pending", intentId |-> 1, token |-> Token(p, "direct")]}
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, candidate, audit>>

CanSwitch(t) ==
    \/ candidate = "validated" /\ Live(t.purpose) /\ t = Token(t.purpose, "direct")
    \/ Fault = "queue" /\ routeFloor[t.purpose] >= t.routeEpoch

Switched(t) ==
    /\ CanSwitch(t)
    /\ selected' = {t.pathId} /\ candidate' = "none"
    /\ badUse' = (badUse \/ ~Current(t) \/ candidate # "validated")
    /\ queued' = Result("Switched")
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, history, forgotten, collateral>>

SwitchRefused(t) ==
    /\ ~CanSwitch(t)
    /\ candidate' = IF t.connection = connectionGeneration /\ candidate = "validated" THEN "none" ELSE candidate
    /\ queued' = Result("SwitchRefused")
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, audit>>

WireWrite(p, path) ==
    /\ queued = {} /\ Live(p) /\ path \in selected
    /\ badUse' = (badUse \/ ~Current(Token(p, path)))
    /\ queued' = Result("Written")
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, candidate,
                   history, forgotten, collateral>>

WriteRefused(p) ==
    /\ queued = {} /\ selected # {} /\ ~Live(p)
    /\ queued' = Result("NoEffect")
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, candidate, audit>>

SendResult(r) ==
    /\ r \in queued /\ r.kind # "pending"
    /\ queued' = {}
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, candidate, audit>>

Frame(p, path) ==
    /\ Live(p) /\ path \in selected
    /\ badUse' = (badUse \/ ~Current(Token(p, path)))
    /\ UNCHANGED <<clock, rights, link, history, forgotten, collateral>>

Lost(g) ==
    /\ authenticated /\ g \in 1..connectionGeneration
    /\ LET close == g = connectionGeneration \/ Fault = "close"
       IN /\ authenticated' = ~close
          /\ selected' = IF close THEN {} ELSE selected
          /\ candidate' = IF close THEN "none" ELSE candidate
          /\ forgotten' = (forgotten \/ (g # connectionGeneration /\ ~authenticated'))
    /\ UNCHANGED <<clock, rights, connectionGeneration, queued, history, badUse, collateral>>

PathLost ==
    /\ candidate \in {"nominated", "validated"} /\ candidate' = "lost"
    /\ UNCHANGED <<clock, rights, connectionGeneration, authenticated, selected, queued, audit>>

Next ==
    \/ Challenge \/ Retry \/ (\E v \in 1..2 : BatchCommitted(v)) \/ DropReply \/ Suspend \/ Expired \/ Transfer \/ Restart
    \/ \E r \in delayed : Confirmed(r)
    \/ Connected \/ Nominated \/ PathValidated \/ PathLost
    \/ \E p \in Purposes :
        \/ Queue(p) \/ WriteRefused(p) \/ (\E v \in 1..2 : Withdraw(p, v))
        \/ \E path \in selected : Frame(p, path) \/ WireWrite(p, path)
    \/ \E r \in queued :
        IF r.kind = "pending" THEN Switched(r.token) \/ SwitchRefused(r.token) ELSE SendResult(r)
    \/ \E g \in 1..connectionGeneration : Lost(g)
Spec == Init /\ [][Next]_vars

RenewalBound == deadline <= original + Lease
NoRevival == ~badUse
GenerationIsolation == ~forgotten
PurposeIsolation == ~collateral
OneSelected == selected \subseteq Paths /\ Cardinality(selected) <= 1
NoRegression == [][connectionGeneration' >= connectionGeneration /\ transfer' >= transfer
                   /\ revision' >= revision
                   /\ \A p \in Purposes : routeFloor'[p] >= routeFloor[p]]_vars
NoRefusal == ~(queued = Result("SwitchRefused") /\ revision > 0 /\ routeFloor["Reader"] = revision)
NoSwitch == ~(selected = {"direct"} /\ Live("Reader"))
NoRenewal == ~(history = "renewed" /\ nonce = 1 /\ bootNow >= Lease /\ connectionGeneration = 1 /\ Live("Reader"))
NoExpiry == history # "expired"
NoRecovery == ~(history = "recovered" /\ connectionGeneration = 2 /\ Live("Reader"))
NoSibling == ~("Origin" \in Purposes /\ routeFloor["Origin"] = revision /\ Live("Reader") /\ selected = {"direct"})
=============================================================================
