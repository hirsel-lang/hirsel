------------------------------- MODULE Places -------------------------------
\* One Place namespace: concurrent ensures at quota, forks, removal, controller
\* loss, a partitioned host and a restored control Store.
\*
\* The control Store commits one transaction at a time. A request, once issued,
\* may be delivered any number of times and at any later moment, so delay,
\* duplication, reordering, loss and the moment of issue need no separate network. An answer that is
\* never delivered is a lost reply.
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS
    Requests,   \* operation -> [grant, key, seed, room, fork]
    Chain,      \* grant -> the accounts it charges: itself, its issuers, the tenant
    Limit,      \* account -> hard budget
    Later,      \* operations issued only after a restore
    MaxGen, MaxEpoch, MaxCuts,
    Fault       \* "None", or the one rule this run breaks

Ops == DOMAIN Requests
Accounts == DOMAIN Limit
Grants == DOMAIN Chain
Slots == 1..Cardinality(Ops)

VARIABLES
    store,      \* the durable control record
    register,   \* the generation source, outside the Store
    epoch,      \* the controller tenure that may commit
    staged,     \* transactions the controller has checked but not committed
    issued,     \* operation -> the generation it was issued in, 0 before
    known,      \* operation -> the last answer its caller received
    link, cuts, \* whether the host reaches the controller
    host,       \* birth -> what its host does with it
    disk,       \* birth -> whether its bytes remain
    confirmed,  \* births whose remover was told the retirement is global
    made,       \* every birth ever assigned: <<generation, birth, operation>>
    gone,       \* every birth ever retired: <<generation, birth>>
    old         \* a superseded Store image, kept only for the fault that uses it

vars == <<store, register, epoch, staged, issued, known, link, cuts, host, disk,
          confirmed, made, gone, old>>
local == <<link, cuts, host, disk, confirmed>>

None == <<"none", 0>>
Fresh(g) == [gen |-> g, entries |-> <<>>, used |-> [a \in Accounts |-> 0],
             receipts |-> [o \in Ops |-> None], off |-> {}]

Standing(s, k) == {i \in DOMAIN s.entries :
    s.entries[i].phase # "retired" /\ s.entries[i].key = k}
Charged(s, a) == Cardinality({i \in DOMAIN s.entries :
    s.entries[i].phase # "retired" /\ a \in Chain[s.entries[i].grant]})
Room(s, g) == \A a \in Chain[g] : s.used[a] < Limit[a]
Credit(s, g) == [a \in Accounts |-> IF a \in Chain[g] /\ s.used[a] > 0
                                    THEN s.used[a] - 1 ELSE s.used[a]]
Debit(s, g) == [a \in Accounts |-> IF a \in Chain[g] THEN s.used[a] + 1 ELSE s.used[a]]
Record(s, o, outcome) == [s EXCEPT !.receipts[o] = outcome]

\* Withdrawing a grant withdraws every grant charged through it.
Off(s, g) == Chain[g] \cap s.off # {}

Create(s, o) ==
    LET r == Requests[o]
        entry == [key |-> r.key, seed |-> r.seed, room |-> r.room, op |-> o,
                  grant |-> r.grant, phase |-> IF r.fork THEN "pending" ELSE "live",
                  erased |-> FALSE]
        paid == IF Fault = "Fork" /\ r.fork THEN s.used ELSE Debit(s, r.grant)
    IN [s EXCEPT !.entries = Append(@, entry), !.used = paid,
                 !.receipts[o] = <<"birth", Len(s.entries) + 1>>]

\* `clear` is what the check at staging said about quota. The transaction asks again.
Ensure(s, o, clear) ==
    LET r == Requests[o]
        here == Standing(s, r.key)
    IN IF issued[o] # s.gen /\ Fault # "Generation" THEN s
       ELSE IF s.receipts[o] # None \/ Off(s, r.grant) THEN s
       ELSE IF here # {} THEN
            LET i == CHOOSE i \in here : TRUE
            IN IF s.entries[i].seed = r.seed /\ s.entries[i].room = r.room
               THEN Record(s, o, <<"birth", i>>) ELSE Record(s, o, <<"conflict", 0>>)
       ELSE IF IF Fault = "Check" THEN clear ELSE Room(s, r.grant)
            THEN Create(s, o) ELSE Record(s, o, <<"exhausted", 0>>)

Settle(s, i) ==
    IF s.entries[i].phase # "pending" THEN s
    ELSE [s EXCEPT !.entries[i].phase = "live",
                   !.used = IF Fault = "Fork" THEN Debit(s, s.entries[i].grant) ELSE @]

Retire(s, i) ==
    IF s.entries[i].phase = "retired" /\ Fault # "Refund" THEN s
    ELSE [s EXCEPT !.entries[i].phase = "retired",
                   !.used = Credit(s, s.entries[i].grant),
                   !.receipts = IF Fault = "Forget"
                                THEN [o \in Ops |-> IF s.receipts[o] = <<"birth", i>>
                                                    THEN None ELSE s.receipts[o]]
                                ELSE @]

Erase(s, i) == [s EXCEPT !.entries[i].erased = TRUE]

Withdraw(s, g) ==
    [s EXCEPT !.off = @ \cup {g},
              !.used = IF Fault = "Issuer" THEN [@ EXCEPT ![g] = 0] ELSE @]

Apply(s, t) ==
    CASE t.do = "ensure" -> Ensure(s, t.on, t.clear)
      [] t.do = "settle" -> Settle(s, t.on)
      [] t.do = "retire" -> Retire(s, t.on)
      [] t.do = "erase" -> Erase(s, t.on)
      [] t.do = "withdraw" -> Withdraw(s, t.on)

\* What the Store answers an operation now.
Answer(s, o) ==
    LET seen == s.receipts[o]
    IN IF issued[o] # s.gen THEN <<"gone", 0>>
       ELSE IF seen = None THEN
            IF Off(s, Requests[o].grant) THEN <<"denied", 0>> ELSE None
       ELSE IF seen[1] # "birth" THEN seen
       ELSE LET e == s.entries[seen[2]] IN
            CASE e.phase = "retired" -> <<"gone", 0>>
              [] e.phase = "pending" -> <<"pending", seen[2]>>
              [] OTHER -> <<"created", seen[2]>>

Init ==
    /\ store = Fresh(1) /\ register = 1 /\ epoch = 1 /\ staged = {}
    /\ issued = [o \in Ops |-> IF o \in Later THEN 0 ELSE 1] /\ known = [o \in Ops |-> None]
    /\ link = TRUE /\ cuts = 0
    /\ host = [i \in Slots |-> "none"] /\ disk = [i \in Slots |-> "none"]
    /\ confirmed = {} /\ made = {} /\ gone = {} /\ old = Fresh(0)

\* The controller takes up a delivered ensure, checks it, and commits later. Two may
\* be in progress at once.
Stage(o) ==
    /\ Cardinality(staged) < 2 /\ \A t \in staged : t.on # o
    /\ issued[o] # 0 /\ store.receipts[o] = None
    /\ issued[o] = store.gen \/ Fault = "Generation"
    /\ staged' = staged \cup {[do |-> "ensure", on |-> o,
                               clear |-> Fault # "Check" \/ Room(store, Requests[o].grant)]}
    /\ UNCHANGED <<store, register, epoch, issued, known, local, made, gone, old>>

Installed(next) ==
    /\ store' = next
    /\ made' = made \cup {<<next.gen, i, next.entries[i].op>> : i \in DOMAIN next.entries}
    /\ gone' = gone \cup {<<next.gen, i>> : i \in
            {i \in DOMAIN next.entries : next.entries[i].phase = "retired"}}

Commit(t) ==
    /\ t \in staged
    /\ staged' = staged \ {t}
    /\ Installed(Apply(store, t))
    /\ UNCHANGED <<register, epoch, issued, known, local, old>>

\* Every other transition depends only on what its own transaction reads.
Due(t) ==
    CASE t.do = "settle" ->
            t.on \in DOMAIN store.entries /\ store.entries[t.on].phase = "pending"
      [] t.do = "retire" ->
            /\ t.on \in DOMAIN store.entries
            /\ store.entries[t.on].phase # "retired" \/ Fault = "Refund"
            /\ \/ link /\ host[t.on] = "stopped"
               \/ host[t.on] = "lost"
               \/ store.entries[t.on].phase = "pending"
               \/ Fault = "Serving"
      [] t.do = "erase" ->
            /\ t.on \in DOMAIN store.entries /\ ~store.entries[t.on].erased
            /\ link /\ (disk[t.on] = "erased" \/ Fault = "Evidence")
            /\ store.entries[t.on].phase = "retired"
      [] t.do = "withdraw" -> t.on \notin store.off

Work == [do : {"settle", "retire", "erase"}, on : Slots] \cup [do : {"withdraw"}, on : {1}]

Do(t) ==
    /\ Due(t)
    /\ Installed(Apply(store, t))
    /\ UNCHANGED <<register, epoch, staged, issued, known, local, old>>

\* An answer reads the durable Store. The caller may ask again at any time.
Reply(o) ==
    /\ issued[o] # 0
    /\ LET ahead == {Apply(store, t) : t \in {t \in staged : Fault = "Early"}}
       IN \E s \in {store} \cup ahead :
            /\ Answer(s, o) # None /\ Answer(s, o) # known[o]
            /\ known' = [known EXCEPT ![o] = Answer(s, o)]
    /\ UNCHANGED <<store, register, epoch, staged, issued, local, made, gone, old>>

\* The controller stops, or a successor takes over. Unfinished work is lost.
Takeover ==
    /\ epoch < MaxEpoch
    /\ epoch' = epoch + 1 /\ staged' = {}
    /\ old' = IF Fault = "Fence" THEN store ELSE old
    /\ UNCHANGED <<store, register, issued, known, local, made, gone>>

\* The deposed controller still runs. The Store refuses its commits, so its view
\* matters only when that fence is missing.
DeposedCommit(o) ==
    /\ Fault = "Fence" /\ epoch > 1 /\ issued[o] = old.gen
    /\ Installed(Ensure(old, o, TRUE))
    /\ old' = store'
    /\ UNCHANGED <<register, epoch, staged, issued, known, local>>

Seat(i) ==
    /\ link /\ i \in DOMAIN store.entries /\ store.entries[i].phase = "live"
    /\ host[i] = "none"
    /\ host' = [host EXCEPT ![i] = "serving"]
    /\ disk' = [disk EXCEPT ![i] = "held"]
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, link, cuts,
                   confirmed, made, gone, old>>

\* An authorized removal stops the Place at once, with or without the controller.
\* The host keeps the intent and retries it.
Stop(i) ==
    /\ host[i] = "serving"
    /\ host' = [host EXCEPT ![i] = "stopped"]
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, link, cuts, disk,
                   confirmed, made, gone, old>>

HostLost(i) ==
    /\ host[i] \in {"serving", "stopped"} /\ disk[i] = "held"
    /\ \A j \in Slots : host[j] # "lost"
    /\ host' = [host EXCEPT ![i] = "lost"] /\ disk' = [disk EXCEPT ![i] = "unknown"]
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, link, cuts,
                   confirmed, made, gone, old>>

Finish(i) ==
    /\ host[i] \in {"stopped", "lost"} /\ i \notin confirmed
    /\ i \in DOMAIN store.entries
    /\ (link /\ store.entries[i].phase = "retired") \/ Fault = "Local"
    /\ confirmed' = confirmed \cup {i}
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, link, cuts, host, disk,
                   made, gone, old>>

Wipe(i) ==
    /\ host[i] = "stopped" /\ disk[i] = "held"
    /\ i \in confirmed \/ Fault = "Eager"
    /\ disk' = [disk EXCEPT ![i] = "erased"]
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, link, cuts, host,
                   confirmed, made, gone, old>>

Cut ==
    /\ link /\ cuts < MaxCuts
    /\ link' = FALSE /\ cuts' = cuts + 1
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, host, disk, confirmed,
                   made, gone, old>>

Heal ==
    /\ ~link /\ link' = TRUE
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, cuts, host, disk,
                   confirmed, made, gone, old>>

\* A copy is taken at any time. Only the fault that mounts it as it stands reads it.
Copy ==
    /\ Fault = "Copy" /\ old.gen = 0 /\ old' = store
    /\ UNCHANGED <<store, register, epoch, staged, issued, known, local, made, gone>>

\* The control Store is lost and replaced. No Place of the old generation still
\* serves, and the replacement starts a generation no copy can hold.
Restore ==
    /\ \A i \in Slots : host[i] # "serving"
    /\ staged' = {}
    /\ IF Fault = "Copy"
       THEN /\ old.gen = store.gen /\ store' = old
            /\ UNCHANGED <<register, host, disk, confirmed>>
       ELSE /\ register < MaxGen /\ register' = register + 1
            /\ store' = Fresh(register')
            /\ host' = [i \in Slots |-> "none"] /\ disk' = [i \in Slots |-> "none"]
            /\ confirmed' = {}
    /\ issued' = [o \in Ops |-> IF issued[o] = 0 THEN register' ELSE issued[o]]
    /\ UNCHANGED <<epoch, known, link, cuts, made, gone, old>>

Next ==
    \/ \E o \in Ops : Stage(o) \/ Reply(o) \/ DeposedCommit(o)
    \/ \E t \in staged : Commit(t)
    \/ \E t \in Work : Do(t)
    \/ \E i \in Slots : Seat(i) \/ Stop(i) \/ HostLost(i) \/ Finish(i) \/ Wipe(i)
    \/ Takeover \/ Cut \/ Heal \/ Copy \/ Restore

Spec == Init /\ [][Next]_vars

\* Each counter is the number of unretired births, forks in progress included.
Conserved == \A a \in Accounts : store.used[a] = Charged(store, a)
Bounded == \A a \in Accounts : Charged(store, a) <= Limit[a]
OneBirthPerKey == \A i, j \in DOMAIN store.entries :
    /\ store.entries[i].phase # "retired" /\ store.entries[j].phase # "retired"
    /\ store.entries[i].key = store.entries[j].key
    => i = j
\* A birth is assigned once, and an operation assigns at most one, ever.
OneBirthPerOperation == \A x, y \in made :
    (<<x[1], x[2]>> = <<y[1], y[2]>> \/ x[3] = y[3]) => x = y
NoStaleIntent == \A x \in made : issued[x[3]] = x[1]
NoResurrection == \A x \in gone :
    store.gen = x[1] => /\ x[2] \in DOMAIN store.entries
                        /\ store.entries[x[2]].phase = "retired"
Acknowledged == \A o \in Ops :
    known[o][1] \in {"created", "pending"} /\ issued[o] = store.gen
        => store.receipts[o] = <<"birth", known[o][2]>>
ConfirmedRetired == \A i \in confirmed : store.entries[i].phase = "retired"
RetiredIsQuiet == \A i \in DOMAIN store.entries :
    store.entries[i].phase = "retired" => host[i] # "serving"
ErasedIsRetired == \A i \in Slots : disk[i] = "erased" =>
    i \in DOMAIN store.entries /\ store.entries[i].phase = "retired"
ErasedIsProved == \A i \in DOMAIN store.entries :
    store.entries[i].erased => disk[i] = "erased"

\* Reachability: each is violated by a run the design must allow.
NeverReused == \A i, j \in DOMAIN store.entries :
    i < j /\ store.entries[i].key = store.entries[j].key => store.entries[i].erased
NeverLate == \A o \in Ops : ~(/\ known[o][1] = "gone" /\ issued[o] = store.gen
                              /\ Standing(store, Requests[o].key) # {})
NeverRaced == ~(\E o, p \in Ops : /\ store.receipts[o][1] = "birth"
                                  /\ store.receipts[p][1] = "exhausted"
                                  /\ Requests[o].fork
                                  /\ store.entries[store.receipts[o][2]].phase = "pending")
NeverWaited == ~(\E i \in Slots : host[i] = "stopped" /\ ~link /\ i \notin confirmed)
NeverOrphaned == ~(\E i \in DOMAIN store.entries :
    store.entries[i].phase = "live" /\ Off(store, store.entries[i].grant))

\* Removal ends in a confirmed retirement and an ensure ends in an answer, given
\* that the partition heals and the controller keeps working.
Fair ==
    /\ \A o \in Ops : SF_vars(Stage(o)) /\ WF_vars(\E t \in staged : t.on = o /\ Commit(t))
    /\ \A i \in Slots : SF_vars(Do([do |-> "retire", on |-> i]))
    /\ \A i \in Slots : WF_vars(Finish(i))
    /\ \A o \in Ops : WF_vars(Reply(o))
Live == Spec /\ Fair /\ WF_vars(Heal)
Unhealed == Spec /\ Fair
Removed == \A i \in Slots : host[i] = "stopped" ~> (i \in confirmed \/ host[i] # "stopped")
Answered == \A o \in Ops : issued[o] # 0 ~> known[o] # None

\* Equivalent and conflicting ensures of one key, and a fork that takes the last slot.
R(g, k, s, f) == [grant |-> g, key |-> k, seed |-> s, room |-> 1, fork |-> f]
SmallChain == <<{1, 3}, {2, 3}>>
SmallLimit == <<1, 1, 1>>
RaceRequests == <<R(1, 1, 1, FALSE), R(2, 1, 1, FALSE), R(1, 1, 2, FALSE)>>
ForkRequests == <<R(1, 1, 1, FALSE), R(2, 2, 1, TRUE), R(2, 1, 2, FALSE)>>
LiveRequests == <<R(1, 1, 1, FALSE), R(2, 1, 2, FALSE)>>
=============================================================================
