--------------------------- MODULE CompilerReuse ---------------------------
(* Views, rows and their publication. README.md maps each action to the compiler.

   Program: X reads A or B as Sel says, and Y is X + 1. B may be absent, and X records that
   absence like any other read. A row is one saved result with everything it read. A view names
   one snapshot and lists the rows established for it. Rows no view lists stay in the pool, where
   only their complete key can justify them. *)
EXTENDS Integers, FiniteSets, TLC

CONSTANTS Fault, Builders, MaxEdits, MaxBuilds, MaxCrashes, MaxDamage

NONE == "none"
Gone == 2
Names == {"X", "Y"}

VARIABLES
    src,        \* the live sources
    pages,      \* rows on disk that read back intact
    bad,        \* rows whose page is damaged
    head,       \* the published root
    lock,       \* the builder holding the folder lock
    build,      \* each builder's process
    asked,      \* what each builder still owes its caller
    lost,       \* rows whose page something outside the design damaged or removed
    replaced,   \* whether a view was replaced by a builder that had not pinned it
    budget

vars == <<src, pages, bad, head, lock, build, asked, lost, replaced, budget>>

Sources == [Sel: {"A", "B"}, A: {0, 1}, B: {0, Gone}]

----------------------------------------------------------------------------
(* The fresh build: what a program gives with no cache at all. *)

FreshX(s) == IF s.Sel = "A" THEN s.A ELSE s.B
Fresh(n, s) == IF n = "X" THEN FreshX(s) ELSE FreshX(s) + 1

XReads(s) == IF s.Sel = "A" THEN [Sel |-> s.Sel, A |-> s.A] ELSE [Sel |-> s.Sel, B |-> s.B]

(* A row computed now. Y reads the X this build established, never the sources. *)
Computed(n, s, have) ==
    IF n = "X"
    THEN [name |-> "X", reads |-> XReads(s), val |-> FreshX(s)]
    ELSE LET x == CHOOSE r \in have : r.name = "X"
         IN [name |-> "Y", reads |-> [X |-> x.val], val |-> x.val + 1]

----------------------------------------------------------------------------
Named(rows, n) == {r \in rows : r.name = n}

(* Damaged bytes that a reader without the seal would take for a row. *)
Garbled(r) == [r EXCEPT !.val = @ + 5]

Readable(rows) ==
    (rows \cap pages) \cup
    (IF Fault = "Seal" THEN {Garbled(r) : r \in rows \cap bad} ELSE {})

(* The complete key: every recorded read, compared with this build's snapshot. *)
KeyFits(r, s, have) ==
    IF r.name = "X"
    THEN \A k \in DOMAIN r.reads : r.reads[k] = s[k]
    ELSE \E x \in Named(have, "X") : r.reads.X = x.val

Changed(s, t) == {k \in {"Sel", "A", "B"} : s[k] /= t[k]}

(* Whether the change from the base's snapshot leaves a row it lists alone. Y depends on what X
   read, so an X the base does not list, or whose row cannot be read, leaves Y unproven. *)
Unaffected(r, base, s) ==
    LET moved == Changed(base.snap, s)
        listed == IF Fault = "Unlisted" THEN base.lists \cup base.pool ELSE base.lists
    IN IF r.name = "X"
       THEN DOMAIN r.reads \cap moved = {}
       ELSE \/ Fault = "Indirect"
            \/ \E x \in Named(Readable(listed), "X") : DOMAIN x.reads \cap moved = {}

Carried(base, s) ==
    LET listed == IF Fault = "Unlisted" THEN base.lists \cup base.pool ELSE base.lists
    IN IF base.at = "none" THEN {} ELSE {r \in Readable(listed) : Unaffected(r, base, s)}

(* The rows this build may take for `n` without computing it. *)
Reusable(b, n) ==
    LET p == build[b]
        known == Readable(p.base.lists \cup p.base.pool)
    IN Named(Carried(p.base, p.snap), n)
       \cup {r \in Named(known, n) : KeyFits(r, p.snap, p.have) \/ Fault = "Slot"}

----------------------------------------------------------------------------
(* `at` says whether there is a root to read. `count` stays 0 unless a fault numbers the roots. *)
Cold == [at |-> "none", count |-> 0, snap |-> [Sel |-> "A", A |-> 0, B |-> 0], lists |-> {}, pool |-> {}]
Unreadable == [Cold EXCEPT !.at = "broken"]
Opened(h) == IF h = Unreadable THEN Cold ELSE h

Idle == [pc |-> "idle", snap |-> Cold.snap, base |-> Cold, have |-> {}, lists |-> {},
         todo |-> {}, reread |-> Cold]

Init ==
    /\ src = Cold.snap
    /\ pages = {}
    /\ bad = {}
    /\ head = Cold
    /\ lock = NONE
    /\ build = [b \in Builders |-> Idle]
    /\ asked = [b \in Builders |-> {}]
    /\ lost = {}
    /\ replaced = FALSE
    /\ budget = [edits |-> MaxEdits, builds |-> MaxBuilds, crashes |-> MaxCrashes,
                 damage |-> MaxDamage]

Edit ==
    /\ budget.edits > 0
    /\ \E s \in Sources :
        /\ Cardinality(Changed(src, s)) = 1
        /\ src' = s
    /\ budget' = [budget EXCEPT !.edits = @ - 1]
    /\ UNCHANGED <<pages, bad, head, lock, build, asked, lost, replaced>>

Ask(b) ==
    /\ asked[b] = {}
    /\ build[b].pc = "idle"
    /\ budget.builds > 0
    /\ \E want \in {{"X"}, {"X", "Y"}} : asked' = [asked EXCEPT ![b] = want]
    /\ budget' = [budget EXCEPT !.builds = @ - 1]
    /\ UNCHANGED <<src, pages, bad, head, lock, build, lost, replaced>>

(* Pin the sources and the root. CompilerSnapshot shows how the sources become one snapshot. *)
Start(b) ==
    /\ build[b].pc = "idle"
    /\ asked[b] /= {}
    /\ build' = [build EXCEPT ![b] = [Idle EXCEPT !.pc = "work", !.snap = src, !.base = Opened(head)]]
    /\ UNCHANGED <<src, pages, bad, head, lock, asked, lost, replaced, budget>>

(* The next name in dependency order. *)
Next1(b) ==
    LET open == asked[b] \ {r.name : r \in build[b].have}
    IN IF "X" \in open THEN {"X"} ELSE open

Reuse(b) ==
    /\ build[b].pc = "work"
    /\ \E n \in Next1(b) : \E r \in Reusable(b, n) :
        build' = [build EXCEPT ![b].have = @ \cup {r}]
    /\ UNCHANGED <<src, pages, bad, head, lock, asked, lost, replaced, budget>>

(* A new row carries the reads just made, even when its value is the old one. *)
Compute(b) ==
    /\ build[b].pc = "work"
    /\ \E n \in Next1(b) :
        LET fresh == Computed(n, build[b].snap, build[b].have)
            old == {r \in Named(Readable(build[b].base.lists), n) : r.val = fresh.val}
            row == IF Fault = "KeepReads" /\ old /= {} THEN CHOOSE r \in old : TRUE ELSE fresh
        IN build' = [build EXCEPT ![b].have = @ \cup {row}]
    /\ UNCHANGED <<src, pages, bad, head, lock, asked, lost, replaced, budget>>

(* The view to publish: this request's rows, and of the others only those proven unaffected. *)
Settle(b) ==
    /\ build[b].pc = "work"
    /\ Next1(b) = {}
    /\ LET p == build[b]
           mine == {r.name : r \in p.have}
           rest == IF Fault = "Omitted" THEN Readable(p.base.lists) ELSE Carried(p.base, p.snap)
           lists == p.have \cup {r \in rest : r.name \notin mine}
           at == IF Fault = "Reread" THEN src ELSE p.snap
       IN build' = [build EXCEPT ![b].lists = lists, ![b].snap = at,
                                 ![b].todo = lists \ pages,
                                 ![b].pc = IF p.base.at = "root" /\ p.base.snap = at
                                              /\ p.base.lists = lists
                                              /\ lists \subseteq pages
                                           THEN "done"
                                           ELSE IF Fault = "RootFirst" THEN "lock" ELSE "write"]
    /\ UNCHANGED <<src, pages, bad, head, lock, asked, lost, replaced, budget>>

(* Each page is staged once. A builder that waited for its pages to survive could be swept for ever. *)
WritePage(b) ==
    /\ build[b].pc = "write"
    /\ \E r \in build[b].todo :
        /\ pages' = pages \cup {r}
        /\ bad' = bad \ {r}
        /\ lost' = lost \ {r}
        /\ build' = [build EXCEPT ![b].todo = @ \ {r}]
    /\ UNCHANGED <<src, head, lock, asked, replaced, budget>>

Written(b) ==
    /\ build[b].pc = "write"
    /\ build[b].todo = {}
    /\ build' = [build EXCEPT ![b].pc = IF Fault = "RootFirst" THEN "done" ELSE "lock"]
    /\ UNCHANGED <<src, pages, bad, head, lock, asked, lost, replaced, budget>>

Lock(b) ==
    /\ build[b].pc = "lock"
    /\ lock = NONE \/ Fault = "Unlocked"
    /\ lock' = b
    /\ build' = [build EXCEPT ![b].pc = "root", ![b].reread = head]
    /\ UNCHANGED <<src, pages, bad, head, asked, lost, replaced, budget>>

Unsaved(b) == build[b].lists \ pages

(* Pages can be reclaimed between staging and publication, so look again under the lock. *)
Repair(b) ==
    /\ build[b].pc = "root"
    /\ Fault \notin {"Reclaimed", "RootFirst"}
    /\ \E r \in Unsaved(b) :
        /\ pages' = pages \cup {r}
        /\ bad' = bad \ {r}
        /\ lost' = lost \ {r}
    /\ UNCHANGED <<src, head, lock, build, asked, replaced, budget>>

(* The root is replaced only if it still reads as the one this build pinned, or if there is none
   to read. A builder that lost adds its rows to the pool and leaves the winner's view alone. *)
Root(b) ==
    LET p == build[b]
        now == Opened(p.reread)
        same == IF Fault = "Count" THEN now.count = p.base.count ELSE now = p.base
        won == now.at = "none" \/ same \/ Fault = "Overwrite"
        mine == [at |-> "root", count |-> IF Fault = "Count" THEN now.count + 1 ELSE 0,
                 snap |-> p.snap, lists |-> p.lists,
                 pool |-> (now.pool \cup now.lists) \ p.lists]
        theirs == [now EXCEPT !.lists = IF Fault = "Merge" THEN @ \cup p.lists ELSE @,
                              !.pool = @ \cup (p.lists \ now.lists)]
    IN /\ p.pc = "root"
       /\ Unsaved(b) = {} \/ Fault \in {"Reclaimed", "RootFirst"}
       /\ head' = IF won THEN mine ELSE theirs
       /\ replaced' = (replaced \/ (won /\ head.at = "root"
                                        /\ [head EXCEPT !.count = 0] /= [p.base EXCEPT !.count = 0]))
       /\ lock' = IF lock = b THEN NONE ELSE lock
       /\ build' = [build EXCEPT ![b].pc = IF Fault = "RootFirst" THEN "write" ELSE "done"]
       /\ UNCHANGED <<src, pages, bad, asked, lost, budget>>

Answer(b) ==
    /\ build[b].pc = "done"
    /\ asked' = [asked EXCEPT ![b] = {}]
    /\ build' = [build EXCEPT ![b] = Idle]
    /\ UNCHANGED <<src, pages, bad, head, lock, lost, replaced, budget>>

----------------------------------------------------------------------------
(* The process dies. Its lock goes with it, and the caller asks again. *)
Crash(b) ==
    /\ budget.crashes > 0
    /\ build[b].pc /= "idle"
    /\ build' = [build EXCEPT ![b] = Idle]
    /\ lock' = IF lock = b /\ Fault /= "HeldLock" THEN NONE ELSE lock
    /\ budget' = [budget EXCEPT !.crashes = @ - 1]
    /\ UNCHANGED <<src, pages, bad, head, asked, lost, replaced>>

(* Pages the root does not name are strays, even while a builder is about to name them. *)
Stray == (pages \cup bad) \ (head.lists \cup head.pool)

Reclaim ==
    /\ lock = NONE
    /\ head /= Unreadable
    /\ \E r \in Stray :
        /\ pages' = pages \ {r}
        /\ bad' = bad \ {r}
    /\ UNCHANGED <<src, head, lock, build, asked, lost, replaced, budget>>

Damage ==
    /\ budget.damage > 0
    /\ budget' = [budget EXCEPT !.damage = @ - 1]
    /\ \/ \E r \in pages :
            /\ pages' = pages \ {r}
            /\ lost' = lost \cup {r}
            /\ \/ bad' = bad \cup {r}
               \/ bad' = bad
            /\ UNCHANGED head
       \/ /\ head.at = "root"
          /\ head' = Unreadable
          /\ UNCHANGED <<pages, bad, lost>>
    /\ UNCHANGED <<src, lock, build, asked, replaced>>

----------------------------------------------------------------------------
Step(b) ==
    \/ Start(b) \/ Reuse(b) \/ Compute(b) \/ Settle(b) \/ WritePage(b) \/ Written(b)
    \/ Lock(b) \/ Repair(b) \/ Root(b) \/ Answer(b)

Next ==
    \/ Edit \/ Reclaim \/ Damage
    \/ \E b \in Builders : Ask(b) \/ Step(b) \/ Crash(b)

Spec == Init /\ [][Next]_vars

(* A live builder keeps going, gets the lock if it keeps coming free, and strays are swept. *)
Fair ==
    /\ \A b \in Builders : WF_vars(Step(b)) /\ SF_vars(Lock(b))
    /\ WF_vars(Reclaim)

Progress == Spec /\ Fair

(* Nobody asks again after a crash. *)
Abandoned ==
    Spec /\ WF_vars(Reclaim)
         /\ \A b \in Builders : WF_vars(Step(b) /\ build[b].pc /= "idle") /\ SF_vars(Lock(b))

----------------------------------------------------------------------------
(* A row a build took or made has the value a fresh build of its snapshot gives. *)
ReusedIsFresh ==
    \A b \in Builders : \A r \in build[b].have : r.val = Fresh(r.name, build[b].snap)

(* A published view lists only what is true of its own snapshot. *)
ViewIsTrue ==
    \A r \in head.lists : r.val = Fresh(r.name, head.snap)

(* A view lists one row for a name. *)
OneRowEach ==
    \A n \in Names : Cardinality(Named(head.lists, n)) <= 1

(* The root never names a page nobody wrote. *)
RootIsBacked ==
    head.lists \cup head.pool \subseteq pages \cup lost

(* A view is replaced only by a builder that had pinned it. *)
WinnerStays == ~replaced

(* A builder that dies leaves its caller's question open, not unanswered, and holds up nobody. *)
Answered == \A b \in Builders : asked[b] /= {} ~> asked[b] = {}
LockComesFree == lock /= NONE ~> lock = NONE
Swept == <>[](head = Unreadable \/ Stray = {})

(* Builders are interchangeable. Only the invariants are checked under this. *)
Alike == Permutations(Builders)

----------------------------------------------------------------------------
(* Each is false somewhere, so the laws above are not true of an empty world. *)
Live(b) == build[b].pc \notin {"idle", "done"}

NeverCarried ==
    ~\E b \in Builders : /\ build[b].pc = "write"
                         /\ {r.name : r \in build[b].lists} /= {r.name : r \in build[b].have}
                         /\ build[b].base.snap /= build[b].snap
NeverMatched ==
    ~\E b \in Builders : \E r \in build[b].have :
        r \in build[b].base.pool /\ r \notin build[b].base.lists
NeverRaced ==
    ~\E b \in Builders : /\ build[b].pc = "root"
                         /\ head.at = "root"
                         /\ build[b].base /= head
                         /\ build[b].snap /= head.snap
NeverDropped ==
    ~(/\ head.at = "root" /\ {r.name : r \in head.lists} = {"X"} /\ Named(head.pool, "Y") /= {})
NeverHealed ==
    ~\E b \in Builders : /\ build[b].pc = "done" /\ lost = {} /\ budget.damage < MaxDamage
                         /\ build[b].lists \subseteq pages /\ build[b].base.at = "root"
NeverOrphaned ==
    ~\E b \in Builders : /\ build[b].pc = "idle" /\ asked[b] /= {} /\ budget.crashes < MaxCrashes
                         /\ Stray /= {}
============================================================================
