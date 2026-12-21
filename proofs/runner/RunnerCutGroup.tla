--------------------------- MODULE RunnerCutGroup ---------------------------
EXTENDS Naturals, FiniteSets

CONSTANT Mutant
VARIABLE s

\* A wave is <<owner_id,counter>>. Project out unused slots by representing
\* them as absent owners (zero). A fifth owner may never evict a fence.
Owners == 1..5
Waves == Owners \X (1..2)
Nil == <<0,0>>
Rival == <<2,1>>
Slots(m) == {i \in Owners : m.high[i] > 0}
Room(m,e) == m.high[e[1]] > 0 \/ Cardinality(Slots(m)) < 4
Fresh(m,e) == e[2] > m.high[e[1]]
Compatible(m,e) ==
    \A p \in m.active : p[1] = e[1] /\ p[2] < e[2]

\* seen is ghost history, including foreign markers fenced while busy.
Raise(m,e) ==
    IF ~Room(m,e) \/ ~Fresh(m,e) THEN m
    ELSE [m EXCEPT !.high[e[1]] = e[2], !.seen = @ \cup {e}]
Admit(m,e) ==
    /\ Room(m,e)
    /\ (Fresh(m,e) \/ Mutant = "ignore_fence")
    /\ (Compatible(m,e) \/ Mutant = "overlap")
Begin(m,e) ==
    [Raise(m,e) EXCEPT
        !.active = IF Compatible(m,e) THEN {e} ELSE @ \cup {e},
        !.timer = TRUE,
        !.reused = ~Fresh(m,e)]
Drop(m) == [m EXCEPT !.active = {}, !.timer = FALSE]
Restart(m) ==
    IF Mutant = "forget" THEN [Drop(m) EXCEPT !.high = [i \in Owners |-> 0]]
    ELSE Drop(m)

Init ==
    s = [member |-> [active |-> {}, high |-> [i \in Owners |-> 0],
                     seen |-> {}, timer |-> FALSE, reused |-> FALSE],
         phase |-> "idle", epoch |-> Nil, next |-> 1, issued |-> {},
         sealed |-> {}, installed |-> {}, abandoned |-> {}, recovered |-> {},
         hubs |-> {}, child |-> Nil, nested |-> FALSE,
         sent |-> FALSE, stamp |-> Nil, delivered |-> FALSE,
         sender |-> 0, receiver |-> 0, logged |-> 0, marked |-> FALSE, forced |-> FALSE]

\* The same member machine in isolation lets five arbitrary roots, including
\* a hub acting as a root, race requests and markers through restarts.
FenceStep ==
    LET m == s.member IN
    \/ \E e \in Waves :
        \/ /\ Admit(m,e)
           /\ s' = [s EXCEPT !.member = Begin(m,e)]
        \/ /\ m.active # {} /\ ~Compatible(m,e) /\ e \notin m.active
           /\ s' = [s EXCEPT !.member = Raise(m,e)]
    \/ /\ m.active # {}
       /\ s' = [s EXCEPT !.member = Restart(m)]

\* One ordered link A -> B. A debit of 7 travels either side of the
\* sender's snapshot. A stamped receive can itself close the channel.
BalanceA == IF s.sent THEN 93 ELSE 100
BalanceB == IF s.delivered THEN 57 ELSE 50
Collecting == s.phase = "collect"
Open(nested) ==
    /\ s.phase = "idle" /\ s.next <= 2 /\ s.installed = {}
    /\ LET e == <<1,s.next>> IN
       s' = [s EXCEPT !.epoch = e, !.next = @ + 1, !.issued = @ \cup {e},
                      !.phase = "collect", !.nested = nested, !.child = Nil,
                      !.sender = 0, !.receiver = 0, !.logged = 0,
                      !.marked = FALSE, !.forced = FALSE]
\* The intermediate owner serializes its own cut and a forwarded parent.
\* It must return the very same epoch to the parent, including owner id.
EnterHub(e) ==
    /\ Collecting /\ s.nested /\ s.child = Nil
    /\ (s.hubs = {} \/ Mutant = "hub_overlap")
    /\ e \in {s.epoch,Rival}
    /\ s' = [s EXCEPT !.hubs = @ \cup {e}]
LeaveHub(e) ==
    /\ e \in s.hubs
    /\ s' = [s EXCEPT !.hubs = @ \ {e}]
Ready == s.sender # 0 /\ s.marked
ChildInstall(e) ==
    /\ e \in s.hubs /\ Ready /\ Collecting
    /\ (e = s.epoch \/ (Mutant = "counter_only" /\ e[2] = s.epoch[2]))
    /\ s' = [s EXCEPT !.child = e, !.hubs = @ \ {e}]
CanCut == Collecting /\ (~s.nested \/ s.epoch \in s.hubs)
Ask ==
    /\ CanCut /\ s.receiver = 0 /\ Admit(s.member,s.epoch)
    /\ s' = [s EXCEPT !.member = Begin(@,s.epoch), !.receiver = BalanceB]
Compete ==
    /\ Collecting /\ s.receiver = 0 /\ s.member.active = {}
    /\ Admit(s.member,Rival)
    /\ s' = [s EXCEPT !.member = Begin(@,Rival)]
Busy(e) ==
    /\ s.member.active # {} /\ e \notin s.member.active
    /\ ~Compatible(s.member,e) /\ UNCHANGED s
FenceRival ==
    /\ s.epoch \in s.member.active
    /\ s' = [s EXCEPT !.member = Raise(@,Rival)]
CutSender ==
    /\ CanCut /\ s.sender = 0
    /\ s' = [s EXCEPT !.sender = BalanceA]
Send ==
    /\ ~s.sent /\ (Collecting \/ s.next = 1)
    /\ s' = [s EXCEPT !.sent = TRUE, !.stamp = IF s.sender = 0 THEN Nil ELSE s.epoch]
\* Either the marker or the matching stamp closes the inbound prefix.
CloseLink(delivering) ==
    /\ ~s.marked
    /\ (s.epoch \in s.member.active \/ (s.receiver = 0 /\ Admit(s.member,s.epoch)))
    /\ s' = [s EXCEPT !.member = Drop(Raise(@,s.epoch)), !.marked = TRUE,
                      !.receiver = IF @ = 0 THEN BalanceB ELSE @,
                      !.forced = delivering /\ s.receiver = 0,
                      !.delivered = delivering \/ s.delivered]
Mark ==
    /\ Collecting /\ s.sender # 0
    /\ (~s.sent \/ s.delivered \/ s.stamp = s.epoch)
    /\ CloseLink(FALSE)
Receive ==
    /\ Collecting /\ s.sent /\ ~s.delivered
    /\ IF s.stamp = s.epoch /\ ~s.marked /\ Mutant # "skip_force"
       THEN IF s.epoch \in s.member.active \/ (s.receiver = 0 /\ Admit(s.member,s.epoch))
            THEN CloseLink(TRUE)
            ELSE s' = [s EXCEPT !.member = Raise(@,s.epoch), !.delivered = TRUE]
       ELSE s' = [s EXCEPT !.delivered = TRUE,
                           !.logged = IF s.epoch \in s.member.active /\ Mutant # "drop_log"
                                      THEN @ + 7 ELSE @]

\* The expected epoch comes from the caller, which can be stale. Snapshots
\* are immutable after seal. Resolution is abstracted by install vs clear.
Seal(e) ==
    /\ e = s.epoch /\ Collecting /\ Ready
    /\ (~s.nested \/ s.child = e \/ (Mutant = "counter_only" /\ s.child[2] = e[2]))
    /\ s' = [s EXCEPT !.phase = "sealed", !.sealed = @ \cup {e}]
Install(e) ==
    /\ e = s.epoch /\ (s.phase = "sealed" \/ (Mutant = "unsealed" /\ Collecting))
    /\ s' = [s EXCEPT !.installed = @ \cup {e}, !.phase = "idle", !.epoch = Nil]
Clear(e) ==
    /\ s.phase # "idle" /\ (s.epoch = e \/ Mutant = "stale_clear")
    /\ s' = [s EXCEPT !.phase = "idle", !.epoch = Nil, !.abandoned = @ \cup {e}]
\* Abandon notification may precede clear or follow recovery. Lost
\* notifications leave a fenced orphan until expiry or member restart.
Abandon(e) ==
    /\ e \in s.member.active
    /\ s' = [s EXCEPT !.member = Drop(@)]
RecoverMember ==
    /\ s.member.active # {}
    /\ s' = [s EXCEPT !.member = Restart(@)]
RecoverOwner(e) ==
    /\ e = s.epoch /\ s.phase # "idle"
    /\ s' = [s EXCEPT !.phase = "idle", !.epoch = Nil, !.abandoned = @ \cup {e},
                      !.recovered = @ \cup {e},
                      !.member = IF e \in @.active /\ Mutant # "leak" THEN Drop(@) ELSE @,
                      !.next = IF Mutant = "rewind" THEN 1 ELSE @]
Exchange ==
    \/ Open(TRUE) \/ Open(FALSE)
    \/ EnterHub(s.epoch) \/ EnterHub(Rival)
    \/ \E e \in s.hubs : LeaveHub(e) \/ ChildInstall(e)
    \/ Ask \/ Compete \/ FenceRival \/ CutSender \/ Send \/ Mark \/ Receive
    \/ RecoverMember \/ Abandon(Rival)
    \/ \E e \in s.issued : Seal(e) \/ Install(e) \/ Clear(e) \/ Abandon(e) \/ RecoverOwner(e)

\* Check each projection from the empty state, without a Cartesian
\* product of unrelated traffic and five-root slot permutations.
VARIABLE fenceOnly
Start == Init /\ fenceOnly \in BOOLEAN
Next == UNCHANGED fenceOnly /\ IF fenceOnly THEN FenceStep ELSE Exchange
Spec == Start /\ [][Next]_<<s,fenceOnly>>

SingleOpen == Cardinality(s.member.active) <= 1 /\ Cardinality(s.hubs) <= 1
Watermarks ==
    /\ Cardinality(Slots(s.member)) <= 4
    /\ \A e \in s.member.seen : s.member.high[e[1]] >= e[2]
    /\ ~s.member.reused
Recovery ==
    /\ s.member.timer = (s.member.active # {})
    /\ \A e \in s.issued : e[2] < s.next
CleanAbandon ==
    /\ s.recovered \subseteq s.abandoned
    /\ s.recovered \cap s.member.active = {}
    /\ s.installed \cap s.abandoned = {}
AtomicCAS ==
    /\ s.installed \subseteq s.sealed
    /\ s.issued = s.abandoned \cup s.installed \cup (IF s.phase = "idle" THEN {} ELSE {s.epoch})
    /\ s.epoch \notin (s.installed \cup s.abandoned)
NestedEpoch == s.nested /\ s.phase = "sealed" => s.child = s.epoch
CausalCut ==
    /\ s.delivered /\ s.stamp = <<1,s.next-1>> =>
          \/ s.marked /\ s.receiver = 50
          \/ ~s.marked /\ ~Fresh(s.member,s.stamp) /\ s.stamp \notin s.member.active
    /\ Ready => s.sender + s.receiver + s.logged = 150
    /\ Ready => (s.logged = 7 <=> s.sender = 93 /\ s.receiver = 50)
NoNestedInstall == ~(s.nested /\ s.installed # {} /\ s.logged = 7)
NoForcedCut == ~(s.forced /\ s.installed # {})
NoFullFence == \A e \in Waves : Room(s.member,e)
NoRecovery == ~(s.next = 3 /\ <<1,1>> \in (s.recovered \cap s.sealed) /\ s.installed # {})
=============================================================================
