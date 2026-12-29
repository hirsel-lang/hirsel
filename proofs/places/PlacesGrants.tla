---------------------------- MODULE PlacesGrants ----------------------------
\* Renewals carry the call authority of the current approval. A launcher
\* may still act on an older lease until it drains or the lease expires.
EXTENDS PlacesApproval, FiniteSets

CONSTANTS
    Hosts,
    Validity,
    MaxCuts, MaxEpoch,
    Fault       \* "None", or the one rule this run breaks

Empty == [left |-> 0, fence |-> 0, names |-> {}]

VARIABLES
    approval,   \* current rights and limits for the installation
    concluded,  \* the withdrawal has drained or expired at every launcher
    mark,       \* the fence of that withdrawal, 0 before
    epoch,
    owed,       \* host -> how long a renewal it was sent may last
    acked,      \* hosts that reached the mark and finished their calls
    mail,       \* host -> a renewal in flight
    lease,      \* host -> how long it may act without the controller
    seen,       \* host -> the newest fence it has honoured
    names,      \* host -> the holders its lease covers
    busy,       \* host -> holders with an unanswered call
    link, cuts

vars == <<approval, concluded, mark, epoch, owed, acked, mail, lease, seen, names, busy, link, cuts>>

Less(n) == IF n = 0 THEN 0 ELSE n - 1
On == Callers(approval)
Fence == IF mark = 0 THEN epoch ELSE epoch + 1

Init ==
    /\ approval = Initial /\ concluded = FALSE
    /\ mark = 0 /\ epoch = 1
    /\ owed = [h \in Hosts |-> 0] /\ acked = {}
    /\ mail = [h \in Hosts |-> Empty] /\ lease = [h \in Hosts |-> 0]
    /\ seen = [h \in Hosts |-> 0] /\ names = [h \in Hosts |-> {}]
    /\ busy = [h \in Hosts |-> {}]
    /\ link = [h \in Hosts |-> TRUE] /\ cuts = 0

Renewed ==
    CASE Fault = "Replaced" -> Callers(Initial)
      [] Fault = "Starter" /\ Web \in On -> On \cup {Rooms}
      [] Fault = "Others" /\ mark > 0 -> {}
      [] OTHER -> On

Renew(h) ==
    /\ link[h]
    /\ mail' = [mail EXCEPT ![h] = [left |-> Validity, fence |-> Fence, names |-> Renewed]]
    /\ owed' = [owed EXCEPT ![h] = Validity]
    /\ UNCHANGED <<approval, concluded, mark, epoch, acked, lease, seen, names, busy, link, cuts>>

\* A deposed controller has not read the withdrawal. The Store refuses to record its
\* renewal, so none leaves unless that fence is missing.
DeposedRenew(h) ==
    /\ Fault = "Deposed" /\ epoch > 1
    /\ mail' = [mail EXCEPT ![h] = [left |-> Validity, fence |-> epoch - 1, names |-> Callers(Initial)]]
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, acked, lease, seen, names, busy, link, cuts>>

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
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, acked, busy, link, cuts>>

Call(h, g) ==
    /\ lease[h] > 0 /\ g \in names[h] /\ g \notin busy[h]
    /\ busy' = [busy EXCEPT ![h] = @ \cup {g}]
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, acked, mail, lease, seen, names, link, cuts>>

Answer(h, g) ==
    /\ g \in busy[h]
    /\ busy' = [busy EXCEPT ![h] = @ \ {g}]
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, acked, mail, lease, seen, names, link, cuts>>

Replace ==
    /\ mark = 0 /\ approval.owner = Replacement.owner
    /\ approval' = Replacement /\ mark' = epoch + 1
    /\ UNCHANGED <<concluded, epoch, owed, acked, mail, lease, seen, names, busy, link, cuts>>

Order(h, f) ==
    /\ link[h] /\ mark > 0 /\ f \in mark..Fence /\ f > seen[h]
    /\ seen' = [seen EXCEPT ![h] = f]
    /\ names' = [names EXCEPT ![h] = IF Fault = "Dropped" THEN @ ELSE @ \cap On]
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, acked, mail, lease, busy, link, cuts>>

Acknowledge(h) ==
    /\ link[h] /\ mark > 0 /\ seen[h] >= mark /\ h \notin acked
    /\ busy[h] \subseteq On \/ Fault = "Drain"
    /\ acked' = acked \cup {h}
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, mail, lease, seen, names, busy, link, cuts>>

Clear(h) == h \in acked \/ owed[h] = 0 \/ (Fault = "Partition" /\ ~link[h])

Conclude ==
    /\ mark > 0 /\ ~concluded /\ \A h \in Hosts : Clear(h)
    /\ concluded' = TRUE
    /\ UNCHANGED <<approval, mark, epoch, owed, acked, mail, lease, seen, names, busy, link, cuts>>

\* A call may not outlive the lease its launcher holds.
Tick ==
    /\ \E h \in Hosts : owed[h] + mail[h].left + lease[h] > 0
    /\ owed' = [h \in Hosts |-> Less(owed[h])]
    /\ mail' = [h \in Hosts |-> IF mail[h].left <= 1 THEN Empty
                                ELSE [mail[h] EXCEPT !.left = @ - 1]]
    /\ lease' = [h \in Hosts |-> Less(lease[h])]
    /\ names' = [h \in Hosts |-> IF lease[h] <= 1 THEN {} ELSE names[h]]
    /\ busy' = [h \in Hosts |-> IF lease[h] <= 1 /\ Fault # "Deadline" THEN {} ELSE busy[h]]
    /\ UNCHANGED <<approval, concluded, mark, epoch, acked, seen, link, cuts>>

\* A successor knows the Store and nothing its predecessor held in memory, so it
\* assumes every launcher was renewed a moment ago.
Takeover ==
    /\ epoch < MaxEpoch /\ epoch' = epoch + 1
    /\ owed' = [h \in Hosts |-> IF Fault = "Takeover" THEN 0 ELSE Validity]
    /\ acked' = {}
    /\ UNCHANGED <<approval, concluded, mark, mail, lease, seen, names, busy, link, cuts>>

Cut(h) ==
    /\ link[h] /\ cuts < MaxCuts
    /\ link' = [link EXCEPT ![h] = FALSE] /\ cuts' = cuts + 1
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, acked, mail, lease, seen, names, busy>>

Heal(h) ==
    /\ ~link[h] /\ link' = [link EXCEPT ![h] = TRUE]
    /\ UNCHANGED <<approval, concluded, mark, epoch, owed, acked, mail, lease, seen, names, busy, cuts>>

Next ==
    \/ \E h \in Hosts : \/ Renew(h) \/ DeposedRenew(h) \/ Receive(h) \/ Acknowledge(h)
                        \/ Cut(h) \/ Heal(h)
                        \/ \E f \in mark..Fence : Order(h, f)
    \/ \E h \in Hosts, g \in Holders : Call(h, g) \/ Answer(h, g)
    \/ Replace
    \/ Conclude \/ Tick \/ Takeover

Spec == Init /\ [][Next]_vars

\* Compare to the requested approval, independently of what the launcher
\* received. Old mail may arrive later, but can no longer be honoured.
WithdrawnIsQuiet == concluded =>
    \A h \in Hosts : (names[h] \cup busy[h]) \cap Dropped = {}
CurrentRights == \A h \in Hosts :
    mark > 0 /\ mail[h].fence >= mark => mail[h].names \subseteq Callers(Replacement)
OwnRights == \A h \in Hosts :
    mark = 0 => mail[h].names \subseteq Callers(Initial)
OthersKeep == \A h \in Hosts :
    mark > 0 /\ mail[h].fence >= mark => Callers(Replacement) \subseteq mail[h].names
Owed == \A h \in Hosts : lease[h] <= owed[h] /\ mail[h].left <= owed[h]
FenceHolds == [][\A h \in Hosts : seen'[h] >= seen[h]]_vars

NeverServedBeside == ~(\E h \in Hosts :
    concluded /\ Jobs \in busy[h] /\ ~link[h])
NeverExpired == ~(\E h \in Hosts :
    concluded /\ h \notin acked /\ ~link[h])
NeverNewCaller == ~(\E h \in Hosts : concluded /\ Rooms \in busy[h])

\* Withdrawal ends even when a launcher never comes back.
Fair ==
    /\ WF_vars(Conclude)
    /\ \A h \in Hosts :
            /\ SF_vars(\E f \in mark..Fence : Order(h, f)) /\ SF_vars(Acknowledge(h))
            /\ \A g \in Holders : WF_vars(Answer(h, g))
Live == Spec /\ Fair /\ WF_vars(Tick)
Timeless == Spec /\ Fair
Withdrawn == mark > 0 ~> concluded
=============================================================================
