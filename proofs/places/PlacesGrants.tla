---------------------------- MODULE PlacesGrants ----------------------------
\* Withdrawing a grant while launchers act on it without asking the controller.
\*
\* A renewal carries the controller's fence, the grants a launcher may honour and
\* how long. The controller records what it may still owe each launcher before the
\* renewal leaves. Every withdrawal and every new tenure raises the fence, and a
\* launcher never goes back to an older one. A withdrawal is concluded once every
\* launcher has reached its fence and finished its calls, or can no longer hold a
\* renewal from before it. Time passes everywhere at once: Validity stands for a
\* bound that already covers clock drift.
EXTENDS Naturals, FiniteSets

CONSTANTS
    Hosts,
    Chain,      \* grant -> itself and every issuer above it
    Absent,     \* grants that exist only once they are delegated
    Validity,
    MaxCuts, MaxEpoch,
    Fault       \* "None", or the one rule this run breaks

Grants == DOMAIN Chain
Empty == [left |-> 0, fence |-> 0, names |-> {}]

VARIABLES
    phase,      \* grant -> "none", "on", "closing" or "off", in the control Store
    asked,      \* the grants whose withdrawal was requested
    mark,       \* the fence of that withdrawal, 0 before
    epoch,
    owed,       \* host -> how long a renewal it was sent may last
    acked,      \* hosts that reached the mark and finished their calls
    mail,       \* host -> a renewal in flight
    lease,      \* host -> how long it may act without the controller
    seen,       \* host -> the newest fence it has honoured
    names,      \* host -> the grants its lease covers
    busy,       \* host -> grants with an unanswered call
    link, cuts

vars == <<phase, asked, mark, epoch, owed, acked, mail, lease, seen, names, busy, link, cuts>>

Less(n) == IF n = 0 THEN 0 ELSE n - 1
Under(g) == {d \in Grants : g \in Chain[d]}
Issuer(d) == CHOOSE p \in Chain[d] \ {d} : Chain[p] = Chain[d] \ {d}
On == {g \in Grants : phase[g] = "on"}
Closing == {g \in Grants : phase[g] = "closing"}
Fence == epoch + Cardinality(asked)

Init ==
    /\ phase = [g \in Grants |-> IF g \in Absent THEN "none" ELSE "on"]
    /\ asked = {} /\ mark = 0 /\ epoch = 1
    /\ owed = [h \in Hosts |-> 0] /\ acked = {}
    /\ mail = [h \in Hosts |-> Empty] /\ lease = [h \in Hosts |-> 0]
    /\ seen = [h \in Hosts |-> 0] /\ names = [h \in Hosts |-> {}]
    /\ busy = [h \in Hosts |-> {}]
    /\ link = [h \in Hosts |-> TRUE] /\ cuts = 0

Renew(h) ==
    /\ link[h]
    /\ mail' = [mail EXCEPT ![h] = [left |-> Validity, fence |-> Fence, names |-> On]]
    /\ owed' = [owed EXCEPT ![h] = Validity]
    /\ UNCHANGED <<phase, asked, mark, epoch, acked, lease, seen, names, busy, link, cuts>>

\* A deposed controller has not read the withdrawal. The Store refuses to record its
\* renewal, so none leaves unless that fence is missing.
DeposedRenew(h) ==
    /\ Fault = "Deposed" /\ epoch > 1
    /\ mail' = [mail EXCEPT ![h] = [left |-> Validity, fence |-> epoch - 1, names |-> Grants]]
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, acked, lease, seen, names, busy, link, cuts>>

\* A renewal may arrive late and across a cut made since. One from before the fence the
\* launcher has reached changes nothing.
Receive(h) ==
    /\ mail[h].left > 0
    /\ mail' = [mail EXCEPT ![h] = Empty]
    /\ IF mail[h].fence >= seen[h] \/ Fault = "Forget"
       THEN /\ lease' = [lease EXCEPT ![h] = mail[h].left]
            /\ seen' = [seen EXCEPT ![h] = mail[h].fence]
            /\ names' = [names EXCEPT ![h] = mail[h].names]
       ELSE UNCHANGED <<lease, seen, names>>
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, acked, busy, link, cuts>>

Call(h, g) ==
    /\ lease[h] > 0 /\ g \in names[h] /\ g \notin busy[h]
    /\ busy' = [busy EXCEPT ![h] = @ \cup {g}]
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, acked, mail, lease, seen, names, link, cuts>>

Answer(h, g) ==
    /\ g \in busy[h]
    /\ busy' = [busy EXCEPT ![h] = @ \ {g}]
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, acked, mail, lease, seen, names, link, cuts>>

\* The launcher passes on a delegation from a grant it honours. The controller decides
\* against its own record, which may already have closed the issuer.
Delegate(h, d) ==
    /\ link[h] /\ lease[h] > 0
    /\ phase[d] = "none" /\ Issuer(d) \in names[h]
    /\ phase[Issuer(d)] = "on" \/ Fault = "Orphan"
    /\ phase' = [phase EXCEPT ![d] = "on"]
    /\ UNCHANGED <<asked, mark, epoch, owed, acked, mail, lease, seen, names, busy, link, cuts>>

Withdraw(g) ==
    /\ asked = {} /\ phase[g] = "on"
    /\ asked' = {g} /\ mark' = epoch + 1
    /\ phase' = [d \in Grants |->
            IF phase[d] = "on" /\ (\/ d = g
                                   \/ d \in Under(g) /\ Fault # "Descendants"
                                   \/ Fault = "Siblings")
            THEN "closing" ELSE phase[d]]
    /\ UNCHANGED <<epoch, owed, acked, mail, lease, seen, names, busy, link, cuts>>

\* The launcher stops honouring closed grants at once and answers when their calls are
\* done. The order may come from the tenure that withdrew them or a later one.
Order(h, f) ==
    /\ link[h] /\ mark > 0 /\ f \in mark..Fence /\ f > seen[h]
    /\ seen' = [seen EXCEPT ![h] = f]
    /\ names' = [names EXCEPT ![h] = {g \in @ : phase[g] = "on"}]
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, acked, mail, lease, busy, link, cuts>>

Acknowledge(h) ==
    /\ link[h] /\ mark > 0 /\ seen[h] >= mark /\ h \notin acked
    /\ busy[h] \subseteq On \/ Fault = "Drain"
    /\ acked' = acked \cup {h}
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, mail, lease, seen, names, busy, link, cuts>>

Clear(h) == h \in acked \/ owed[h] = 0 \/ (Fault = "Partition" /\ ~link[h])

Conclude ==
    /\ Closing # {} /\ \A h \in Hosts : Clear(h)
    /\ phase' = [d \in Grants |-> IF phase[d] = "closing" THEN "off" ELSE phase[d]]
    /\ UNCHANGED <<asked, mark, epoch, owed, acked, mail, lease, seen, names, busy, link, cuts>>

\* A call may not outlive the lease its launcher holds.
Tick ==
    /\ \E h \in Hosts : owed[h] + mail[h].left + lease[h] > 0
    /\ owed' = [h \in Hosts |-> Less(owed[h])]
    /\ mail' = [h \in Hosts |-> IF mail[h].left <= 1 THEN Empty
                                ELSE [mail[h] EXCEPT !.left = @ - 1]]
    /\ lease' = [h \in Hosts |-> Less(lease[h])]
    /\ names' = [h \in Hosts |-> IF lease[h] <= 1 THEN {} ELSE names[h]]
    /\ busy' = [h \in Hosts |-> IF lease[h] <= 1 /\ Fault # "Deadline" THEN {} ELSE busy[h]]
    /\ UNCHANGED <<phase, asked, mark, epoch, acked, seen, link, cuts>>

\* A successor knows the Store and nothing its predecessor held in memory, so it
\* assumes every launcher was renewed a moment ago.
Takeover ==
    /\ epoch < MaxEpoch /\ epoch' = epoch + 1
    /\ owed' = [h \in Hosts |-> IF Fault = "Takeover" THEN 0 ELSE Validity]
    /\ acked' = {}
    /\ UNCHANGED <<phase, asked, mark, mail, lease, seen, names, busy, link, cuts>>

Cut(h) ==
    /\ link[h] /\ cuts < MaxCuts
    /\ link' = [link EXCEPT ![h] = FALSE] /\ cuts' = cuts + 1
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, acked, mail, lease, seen, names, busy>>

Heal(h) ==
    /\ ~link[h] /\ link' = [link EXCEPT ![h] = TRUE]
    /\ UNCHANGED <<phase, asked, mark, epoch, owed, acked, mail, lease, seen, names, busy, cuts>>

Next ==
    \/ \E h \in Hosts : \/ Renew(h) \/ DeposedRenew(h) \/ Receive(h) \/ Acknowledge(h)
                        \/ Cut(h) \/ Heal(h)
                        \/ \E f \in mark..Fence : Order(h, f)
    \/ \E h \in Hosts, g \in Grants : Call(h, g) \/ Answer(h, g)
    \/ \E h \in Hosts, d \in Absent : Delegate(h, d)
    \/ \E g \in Grants : Withdraw(g)
    \/ Conclude \/ Tick \/ Takeover

Spec == Init /\ [][Next]_vars

\* A concluded withdrawal leaves nothing that can act on the grant or below it.
WithdrawnIsQuiet == \A g \in asked : phase[g] = "off" =>
    \A h \in Hosts, d \in Under(g) : d \notin names[h] /\ d \notin busy[h]
OthersKeep == \A g \in Grants : phase[g] \in {"closing", "off"} => Chain[g] \cap asked # {}
Owed == \A h \in Hosts : lease[h] <= owed[h] /\ mail[h].left <= owed[h]
FenceHolds == [][\A h \in Hosts : seen'[h] >= seen[h]]_vars

NeverServedBeside == ~(\E a \in asked, g \in Grants, h \in Hosts :
    phase[a] = "off" /\ a \notin Chain[g] /\ g \in busy[h] /\ ~link[h])
NeverExpired == ~(\E a \in asked, h \in Hosts :
    phase[a] = "off" /\ h \notin acked /\ ~link[h])
NeverDelegated == ~(\E a \in asked, d \in Absent : a \in Chain[d] /\ phase[d] = "off")

\* Withdrawal ends even when a launcher never comes back.
Fair ==
    /\ WF_vars(Conclude)
    /\ \A h \in Hosts :
            /\ SF_vars(\E f \in mark..Fence : Order(h, f)) /\ SF_vars(Acknowledge(h))
            /\ \A g \in Grants : WF_vars(Answer(h, g))
Live == Spec /\ Fair /\ WF_vars(Tick)
Timeless == Spec /\ Fair
Withdrawn == \A g \in Grants : phase[g] = "closing" ~> phase[g] = "off"

\* Grant 2 is delegated from 1. Grant 3 is 1's sibling.
Tree == <<{1}, {1, 2}, {3}>>
=============================================================================
