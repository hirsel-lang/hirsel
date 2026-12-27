---------------------------- MODULE CompilerPlan ---------------------------
(* Which result words each function leaves out, planned warm and planned fresh. README.md maps
   each action to the compiler.

   F returns (w1, G().2, v) and G returns (u, x, v). Main and Aside call F and read some of its
   words; Aside is checked but no root reaches it. G may take its second word from F, which closes
   a cycle. A plan visits F and G in declaration order, and what a visit sees of the other function
   depends on whether that one has settled. *)
EXTENDS Integers, FiniteSets, Sequences, TLC

CONSTANTS Fault, MaxBuilds

Words == 1..3
Funs == {"F", "G"}
Opaque == 9     \* a value only running the program gives
None == [k \in {} |-> 0]

NoCall == [calls |-> FALSE, reads |-> {}]
Reading(ws) == [calls |-> TRUE, reads |-> ws]

Programs == [
    order: {<<"F", "G">>, <<"G", "F">>},
    w1: {"zero", "dyn"},
    x: {"zero", "dyn", "back"},
    main: {NoCall, Reading({}), Reading({1}), Reading({1, 3})},
    aside: {NoCall, Reading({3})}]

VARIABLES
    prog,       \* the current program
    pc,
    plan,       \* the plan being made
    rows,       \* what the last build observed at each function's first visit
    mask,       \* the last build's demand
    seen,       \* what this build's first visits observed so far
    reach,      \* the functions the last finished image holds
    frags,      \* the last lowering of each function and of Main
    builds

vars == <<prog, pc, plan, rows, mask, seen, reach, frags, builds>>

Other(i) == IF i = "F" THEN "G" ELSE "F"
Body(p, i) == IF i = "F" THEN p.w1 ELSE p.x

----------------------------------------------------------------------------
(* Demand: what every current caller reads, wherever it is. *)

Contributions(p, i) ==
    IF i = "G" THEN {Reading({2})}
    ELSE {p.main, p.aside, IF p.x = "back" THEN Reading({1}) ELSE NoCall}

Called(p, i) == \E c \in Contributions(p, i) : c.calls
ReadsOf(p, i) == UNION {c.reads : c \in Contributions(p, i)}

(* The lowering may add a call nobody wrote, and that one reads every word. *)
Demand(p, i) == IF Called(p, i) THEN ReadsOf(p, i) ELSE Words

WarmDemand(i) ==
    CASE Fault = "Sticky" -> Demand(prog, i) \cup (IF builds < MaxBuilds - 1 THEN mask[i] ELSE {})
      [] Fault = "Reached" /\ i = "F" /\ prog.main.calls -> prog.main.reads
      [] Fault = "LastCaller" /\ ~Called(prog, i) -> {}
      [] OTHER -> Demand(prog, i)

----------------------------------------------------------------------------
(* The planner. A visit observes the words every return of `i` gives as the same constant. *)

Constants(p, i, known) ==
    IF i = "F"
    THEN (IF p.w1 = "zero" THEN 1 :> 0 ELSE None)
         @@ (IF 2 \in DOMAIN known["G"] THEN 2 :> known["G"][2] ELSE None)
    ELSE CASE p.x = "zero" -> 2 :> 0
           [] p.x = "back" /\ 1 \in DOMAIN known["F"] -> 2 :> known["F"][1]
           [] OTHER -> None

Callees(p, i) == IF i = "F" THEN {"G"} ELSE IF p.x = "back" THEN {"F"} ELSE {}

(* With three words, leaving out any one leaves at most two. *)
LeftOut(same, read) == [w \in DOMAIN same \cup (Words \ read) |->
                            IF w \in DOMAIN same THEN same[w] ELSE 0]

Begin(p) == [known |-> [i \in Funs |-> None], unread |-> [i \in Funs |-> None],
             open |-> Funs, queue |-> p.order, users |-> [i \in Funs |-> {}]]

(* The decision at one visit, the same for an observed row and a saved one. *)
Visit(st, i, callees, same, words, wakes) ==
    LET waits == IF DOMAIN same = {} THEN callees \cap st.open ELSE {}
        users == [c \in Funs |-> st.users[c] \cup (IF c \in waits /\ wakes THEN {i} ELSE {})]
        rest == Tail(st.queue)
        settles == DOMAIN words /= {} /\ waits = {}
        woken == IF DOMAIN same = {} THEN {}
                 ELSE {u \in users[i] \cap (st.open \ {i}) : \A k \in DOMAIN rest : rest[k] /= u}
    IN IF settles
       THEN [known |-> [st.known EXCEPT ![i] = words], unread |-> st.unread,
             open |-> st.open \ {i}, users |-> [users EXCEPT ![i] = {}],
             queue |-> rest \o (IF woken = {} THEN <<>> ELSE <<CHOOSE u \in woken : TRUE>>)]
       ELSE [st EXCEPT !.unread[i] = words, !.users = users, !.queue = rest]

(* What waited for a callee that never settled with a constant keeps its last omissions. *)
Close(st) == [i \in Funs |-> IF i \in st.open THEN st.unread[i] ELSE st.known[i]]

RECURSIVE Finish(_, _)
Finish(p, st) ==
    IF st.queue = <<>> THEN Close(st)
    ELSE LET i == Head(st.queue)
             same == Constants(p, i, st.known)
         IN Finish(p, Visit(st, i, Callees(p, i), same, LeftOut(same, Demand(p, i)), TRUE))

FreshPlan(p) == Finish(p, Begin(p))

----------------------------------------------------------------------------
(* The image: Main, and what the current roots reach. *)

RECURSIVE Closure(_, _)
Closure(p, s) ==
    LET more == s \cup UNION {Callees(p, i) : i \in s}
    IN IF more = s THEN s ELSE Closure(p, more)

FreshReach(p) == Closure(p, IF p.main.calls THEN {"F"} ELSE {})

(* A function's lowering depends on its body, on its own convention and on its callees'. *)
FreshFrag(p, i, known) ==
    IF i = "Main"
    THEN [body |-> p.main, own |-> None, callees |-> IF p.main.calls THEN "F" :> known["F"] ELSE None]
    ELSE [body |-> Body(p, i), own |-> known[i], callees |-> [c \in Callees(p, i) |-> known[c]]]

WarmReach ==
    IF Fault = "Cycle"
    THEN Closure(prog, FreshReach(prog)
                       \cup {i \in reach : \E c \in reach : i \in Callees(prog, c)})
    ELSE FreshReach(prog)

----------------------------------------------------------------------------
NoRow == [body |-> "none", same |-> None, words |-> None, visible |-> None]
Unseen == [i \in Funs |-> NoRow]

Init ==
    /\ prog \in Programs
    /\ pc = "idle"
    /\ plan = Begin(prog)
    /\ rows = Unseen
    /\ seen = Unseen
    /\ mask = [i \in Funs |-> {}]
    /\ reach = {}
    /\ frags = None
    /\ builds = MaxBuilds

(* One edit: swap the declarations, change a body, or change what a caller reads. *)
Edit ==
    /\ pc = "done"
    /\ builds > 0
    /\ \E q \in Programs :
        /\ Cardinality({k \in DOMAIN prog : prog[k] /= q[k]}) = 1
        /\ prog' = q
    /\ pc' = "idle"
    /\ plan' = Begin(prog')
    /\ UNCHANGED <<rows, mask, seen, reach, frags, builds>>

Start ==
    /\ pc = "idle"
    /\ pc' = "plan"
    /\ builds' = builds - 1
    /\ seen' = Unseen
    /\ UNCHANGED <<prog, plan, rows, mask, reach, frags>>

Visible(p, i, known) == [c \in Callees(p, i) |-> known[c]]

Fits(i, row) ==
    /\ row.body = Body(prog, i)
    /\ row.visible = Visible(prog, i, plan.known) \/ Fault = "Names"

Advance(i, same, words, wakes) ==
    /\ plan' = Visit(plan, i, Callees(prog, i), same, words, wakes)
    /\ seen' = IF seen[i] /= NoRow THEN seen
               ELSE [seen EXCEPT ![i] = [body |-> Body(prog, i), same |-> same, words |-> words,
                                         visible |-> Visible(prog, i, plan.known)]]
    /\ UNCHANGED <<prog, pc, rows, mask, reach, frags, builds>>

(* Observe the body. The result waits for its turn, so it saw what the turn sees. *)
Observe ==
    /\ pc = "plan" /\ plan.queue /= <<>>
    /\ LET i == Head(plan.queue)
           known == IF Fault = "Turn" THEN Begin(prog).known ELSE plan.known
           same == Constants(prog, i, known)
       IN Advance(i, same, LeftOut(same, WarmDemand(i)), TRUE)

(* Take the saved observation, under the demand of this build. A woken function is observed. *)
Replay ==
    /\ pc = "plan" /\ plan.queue /= <<>>
    /\ LET i == Head(plan.queue) IN
        /\ rows[i] /= NoRow /\ seen[i] = NoRow
        /\ Fits(i, rows[i])
        /\ LET same == rows[i].same
               words == IF Fault = "OldWords" THEN rows[i].words ELSE LeftOut(same, WarmDemand(i))
           IN Advance(i, same, words, Fault /= "Wakeup")

(* Lower what the image holds, or take a saved lowering whose whole key fits. *)
Lower ==
    /\ pc = "plan" /\ plan.queue = <<>>
    /\ LET known == Close(plan)
           held == WarmReach
           want(i) == FreshFrag(prog, i, known)
           fits(i) == /\ i \in DOMAIN frags
                      /\ frags[i].body = want(i).body
                      /\ frags[i].own = want(i).own
           made(i) == CASE Fault = "Convention" /\ fits(i) -> frags[i]
                        [] Fault = "Probe" /\ i /= "Main" -> [want(i) EXCEPT !.own = None]
                        [] OTHER -> want(i)
       IN /\ frags' = [i \in held \cup {"Main"} |-> made(i)]
          /\ reach' = held
          /\ plan' = [plan EXCEPT !.known = known, !.open = {}]
    /\ mask' = [i \in Funs |-> WarmDemand(i)]
    /\ rows' = seen
    /\ pc' = "done"
    /\ UNCHANGED <<prog, seen, builds>>

Next == Edit \/ Start \/ Observe \/ Replay \/ Lower
Spec == Init /\ [][Next]_vars
Progress == Spec /\ WF_vars(Start \/ Observe \/ Replay \/ Lower)

----------------------------------------------------------------------------
(* A warm plan is the fresh plan of the same program, and so is the image it lowers. *)
PlanIsFresh == pc = "done" => plan.known = FreshPlan(prog)
ImageIsFresh ==
    pc = "done" =>
        frags = [i \in FreshReach(prog) \cup {"Main"} |-> FreshFrag(prog, i, FreshPlan(prog))]

(* What the word of a result really is, from the bodies alone. *)
RECURSIVE Real(_, _, _)
Real(p, i, w) ==
    CASE i = "F" /\ w = 1 -> IF p.w1 = "zero" THEN 0 ELSE Opaque
      [] i = "F" /\ w = 2 -> Real(p, "G", 2)
      [] i = "G" /\ w = 2 -> CASE p.x = "zero" -> 0
                               [] p.x = "back" -> Real(p, "F", 1)
                               [] OTHER -> Opaque
      [] OTHER -> Opaque

(* Every word some caller reads is returned, or is the constant the caller puts there. *)
ReadersGetTheirWords ==
    pc = "done" =>
        \A i \in Funs : \A w \in Demand(prog, i) \cap DOMAIN plan.known[i] :
            plan.known[i][w] = Real(prog, i, w)

(* A call and the function it calls agree on the words left out. *)
ConventionsAgree ==
    pc = "done" => \A c \in DOMAIN frags : \A i \in DOMAIN frags[c].callees :
                        i \in DOMAIN frags /\ frags[i].own = frags[c].callees[i]

(* Nothing is held only by the cycle it is in. *)
HeldIsReached == pc = "done" => reach = FreshReach(prog)

Plans == pc = "plan" ~> pc = "done"

----------------------------------------------------------------------------
Warm == builds < MaxBuilds - 1
Replayed(i) == seen[i] /= NoRow /\ rows[i] = seen[i]

NeverReplayed == ~(Warm /\ pc = "plan" /\ plan.queue = <<>> /\ \A i \in Funs : Replayed(i))
NeverSwapped ==
    ~(/\ Warm /\ pc = "plan" /\ plan.queue = <<>>
      /\ rows["F"].body = seen["F"].body /\ rows["G"].body = seen["G"].body
      /\ DOMAIN rows["F"].same = {1} /\ DOMAIN seen["F"].same = {1, 2})
NeverWoken ==
    ~(pc = "plan" /\ Len(plan.queue) = 1 /\ seen[Head(plan.queue)] /= NoRow)
NeverUncalled == ~(pc = "done" /\ Warm /\ mask["F"] = Words /\ ~Called(prog, "F") /\ reach = {})
NeverDiscarded == ~(pc = "done" /\ mask["F"] = {})
============================================================================
