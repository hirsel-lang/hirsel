-------------------------- MODULE CompilerPublish --------------------------
(* How a build hands its result to the publisher and ends. README.md maps each action to the
   compiler, and CompilerHistory has the save itself.

   A build takes the flight of its key, so that others with the key wait for it. It takes the
   guard of a slot, stages its stream there, writes a receipt that says `queued`, lets the guard
   go and sends the publisher a ticket. The publisher takes the guard back, reads the stream,
   saves it and writes the outcome in the receipt. Anybody may die at any point, and guards and
   flights go with whoever held them. *)
EXTENDS Integers, FiniteSets, TLC

CONSTANTS Fault, Builds, Slots, Keys, MaxBuilds, MaxStops, MaxDamage

NONE == "none"
Publisher == "publisher"

VARIABLES
    receipt,    \* each slot's receipt
    stream,     \* each slot's staged stream
    guard,      \* who holds each slot
    flight,     \* the build that holds each key, and who shares it
    run,        \* each build's process
    pub,        \* the publisher
    inbox,      \* tickets sent and not yet received
    saved,      \* the builds in the history
    torn,       \* whether a stream that was not one build's whole stream was saved
    taken,      \* whether a stream went while somebody was using it
    robbed,     \* whether a receipt was settled for a ticket it was not written for
    budget

vars == <<receipt, stream, guard, flight, run, pub, inbox, saved, torn, taken, robbed, budget>>

NoReceipt == [stamp |-> 0, by |-> 0, state |-> "none", old |-> FALSE]
NoStream == [by |-> 0, size |-> "none"]
NoTicket == [slot |-> CHOOSE s \in Slots : TRUE, stamp |-> 0, by |-> 0,
             key |-> CHOOSE k \in Keys : TRUE]
Idle == [pc |-> "idle", key |-> CHOOSE k \in Keys : TRUE, by |-> 0, ticket |-> NoTicket]
Resting == [pc |-> "idle", ticket |-> NoTicket, read |-> NoStream]

Init ==
    /\ receipt = [s \in Slots |-> NoReceipt]
    /\ stream = [s \in Slots |-> NoStream]
    /\ guard = [s \in Slots |-> NONE]
    /\ flight = [k \in Keys |-> [held |-> NONE, shared |-> {}]]
    /\ run = [b \in Builds |-> Idle]
    /\ pub = Resting
    /\ inbox = {}
    /\ saved = {}
    /\ torn = FALSE
    /\ taken = FALSE
    /\ robbed = FALSE
    /\ budget = [builds |-> MaxBuilds, stops |-> MaxStops, damage |-> MaxDamage]

Go(b, pc) == run' = [run EXCEPT ![b].pc = pc]
Slot(b) == run[b].ticket.slot
Free(s) == guard[s] = NONE \/ Fault = "Unguarded"
Leave(who) == [k \in Keys |-> [held |-> IF flight[k].held = who THEN NONE ELSE flight[k].held,
                               shared |-> flight[k].shared \ {who}]]
Drop(who) == [s \in Slots |-> IF guard[s] = who THEN NONE ELSE guard[s]]

(* The slots whose stream somebody still needs. *)
InUse(s) ==
    \/ \E b \in Builds : run[b].pc \in {"full", "record"} /\ Slot(b) = s
    \/ pub.pc = "read" /\ pub.ticket.slot = s
    \/ receipt[s].state = "queued" /\ ~receipt[s].old

----------------------------------------------------------------------------
Ask(b) ==
    /\ run[b].pc = "idle"
    /\ budget.builds > 0
    /\ \E k \in Keys :
        run' = [run EXCEPT ![b] = [Idle EXCEPT !.pc = "wait", !.key = k,
                                              !.by = MaxBuilds - budget.builds + 1]]
    /\ budget' = [budget EXCEPT !.builds = @ - 1]
    /\ UNCHANGED <<receipt, stream, guard, flight, pub, inbox, saved, torn, taken, robbed>>

Fly(b) ==
    LET k == run[b].key
    IN /\ run[b].pc = "wait"
       /\ flight[k] = [held |-> NONE, shared |-> {}]
       /\ flight' = [flight EXCEPT ![k].held = b]
       /\ Go(b, "build")
       /\ UNCHANGED <<receipt, stream, guard, pub, inbox, saved, torn, taken, robbed, budget>>

(* The build shares its flight, so that the publisher can join before the build leaves. *)
Built(b) ==
    /\ run[b].pc = "build"
    /\ flight' = [flight EXCEPT ![run[b].key] = [held |-> NONE, shared |-> {b}]]
    /\ Go(b, "reserve")
    /\ UNCHANGED <<receipt, stream, guard, pub, inbox, saved, torn, taken, robbed, budget>>

Spare(s) == receipt[s].state /= "queued" \/ receipt[s].old

(* The first look takes no guard. With no slot to spare the build is not saved. *)
Reserve(b) ==
    /\ run[b].pc = "reserve"
    /\ \/ \E s \in Slots :
            /\ Spare(s)
            /\ run' = [run EXCEPT ![b].pc = "take", ![b].ticket.slot = s]
       \/ /\ \A s \in Slots : ~Spare(s) \/ guard[s] /= NONE
          /\ Go(b, "leave")
    /\ UNCHANGED <<receipt, stream, guard, flight, pub, inbox, saved, torn, taken, robbed, budget>>

Take(b) ==
    LET s == Slot(b)
    IN /\ run[b].pc = "take"
       /\ IF Free(s) /\ (Spare(s) \/ Fault = "Peeked")
          THEN /\ guard' = [guard EXCEPT ![s] = b]
               /\ stream' = [stream EXCEPT ![s] = [by |-> run[b].by, size |-> "part"]]
               /\ taken' = (taken \/ InUse(s))
               /\ run' = [run EXCEPT ![b].pc = "stage",
                                     ![b].ticket = [slot |-> s, stamp |-> receipt[s].stamp + 1,
                                                    by |-> run[b].by, key |-> run[b].key]]
          ELSE Go(b, "reserve") /\ UNCHANGED <<guard, stream, taken>>
       /\ UNCHANGED <<receipt, flight, pub, inbox, saved, torn, robbed, budget>>

Stage(b) ==
    /\ run[b].pc = "stage"
    /\ stream' = [stream EXCEPT ![Slot(b)].size = "whole"]
    /\ Go(b, "full")
    /\ UNCHANGED <<receipt, guard, flight, pub, inbox, saved, torn, taken, robbed, budget>>

(* The stamp is the slot's own. Another build's ticket never fits it. *)
Queue(b) ==
    LET t == run[b].ticket
    IN /\ run[b].pc = "full"
       /\ receipt' = [receipt EXCEPT ![t.slot] = [stamp |-> t.stamp, by |-> t.by,
                                                  state |-> "queued", old |-> FALSE]]
       /\ guard' = [guard EXCEPT ![t.slot] = IF @ = b THEN NONE ELSE @]
       /\ Go(b, "send")
       /\ UNCHANGED <<stream, flight, pub, inbox, saved, torn, taken, robbed, budget>>

(* The publisher may not be reachable. Then the build settles its own receipt. *)
Send(b) ==
    /\ run[b].pc = "send"
    /\ \/ inbox' = inbox \cup {run[b].ticket} /\ Go(b, "leave")
       \/ Go(b, "undo") /\ UNCHANGED inbox
    /\ UNCHANGED <<receipt, stream, guard, flight, pub, saved, torn, taken, robbed, budget>>

Fits(t) == /\ receipt[t.slot].state = "queued"
           /\ receipt[t.slot].stamp = t.stamp \/ Fault = "Unstamped"

Settled(s, state) ==
    /\ receipt' = [receipt EXCEPT ![s].state = state, ![s].old = FALSE]
    /\ stream' = [stream EXCEPT ![s] = NoStream]

Undo(b) ==
    LET t == run[b].ticket
    IN /\ run[b].pc = "undo"
       /\ IF guard[t.slot] = NONE /\ Fits(t)
          THEN Settled(t.slot, "dropped") /\ robbed' = (robbed \/ receipt[t.slot].by /= t.by)
          ELSE UNCHANGED <<receipt, stream, robbed>>
       /\ Go(b, "leave")
       /\ UNCHANGED <<guard, flight, pub, inbox, saved, torn, taken, budget>>

End(b) ==
    /\ run[b].pc = "leave"
    /\ flight' = Leave(b)
    /\ run' = [run EXCEPT ![b] = Idle]
    /\ UNCHANGED <<receipt, stream, guard, pub, inbox, saved, torn, taken, robbed, budget>>

----------------------------------------------------------------------------
Receive ==
    /\ pub.pc = "idle"
    /\ \E t \in inbox :
        /\ inbox' = inbox \ {t}
        /\ IF Free(t.slot) /\ Fits(t)
           THEN /\ guard' = [guard EXCEPT ![t.slot] = Publisher]
                /\ pub' = [Resting EXCEPT !.pc = "join", !.ticket = t]
           ELSE UNCHANGED <<guard, pub>>
    /\ UNCHANGED <<receipt, stream, flight, run, saved, torn, taken, robbed, budget>>

(* The publisher joins the flight if it can, and saves the build without it if it cannot. *)
Join ==
    /\ pub.pc = "join"
    /\ pub' = [pub EXCEPT !.pc = "read"]
    /\ LET k == pub.ticket.key
       IN flight' = IF flight[k].held = NONE
                    THEN [flight EXCEPT ![k].shared = @ \cup {Publisher}] ELSE flight
    /\ UNCHANGED <<receipt, stream, guard, run, inbox, saved, torn, taken, robbed, budget>>

(* The ticket has the digest of the whole stream. *)
Read ==
    LET s == pub.ticket.slot
        whole == stream[s] = [by |-> pub.ticket.by, size |-> "whole"]
    IN /\ pub.pc = "read"
       /\ pub' = [pub EXCEPT !.read = stream[s],
                             !.pc = IF whole \/ Fault = "Undigested"
                                    THEN IF Fault = "Early" THEN "settle" ELSE "save"
                                    ELSE "fail"]
       /\ UNCHANGED <<receipt, stream, guard, flight, run, inbox, saved, torn, taken, robbed, budget>>

Commit ==
    /\ pub.pc = "save"
    /\ saved' = saved \cup {pub.read.by}
    /\ torn' = (torn \/ pub.read.size /= "whole")
    /\ IF Fault = "Early"
       THEN pub' = Resting /\ guard' = Drop(Publisher) /\ flight' = Leave(Publisher)
       ELSE pub' = [pub EXCEPT !.pc = "settle"] /\ UNCHANGED <<guard, flight>>
    /\ UNCHANGED <<receipt, stream, run, inbox, taken, robbed, budget>>

Settle ==
    LET s == pub.ticket.slot
    IN /\ pub.pc \in {"settle", "fail"}
       /\ Settled(s, IF pub.pc = "settle" THEN "saved" ELSE "failed")
       /\ robbed' = (robbed \/ receipt[s].by /= pub.ticket.by)
       /\ IF Fault = "Early" /\ pub.pc = "settle"
          THEN pub' = [pub EXCEPT !.pc = "save"] /\ UNCHANGED <<guard, flight>>
          ELSE pub' = Resting /\ guard' = Drop(Publisher) /\ flight' = Leave(Publisher)
       /\ UNCHANGED <<run, inbox, saved, torn, taken, budget>>

(* A receipt nobody took in a minute is given up, by the next build that looks. *)
Age(s) ==
    /\ receipt[s].state = "queued"
    /\ ~receipt[s].old
    /\ receipt' = [receipt EXCEPT ![s].old = TRUE]
    /\ UNCHANGED <<stream, guard, flight, run, pub, inbox, saved, torn, taken, robbed, budget>>

Sweep(s) ==
    /\ receipt[s].state = "queued"
    /\ receipt[s].old
    /\ Free(s)
    /\ taken' = (taken \/ InUse(s))
    /\ Settled(s, "dropped")
    /\ UNCHANGED <<guard, flight, run, pub, inbox, saved, torn, robbed, budget>>

----------------------------------------------------------------------------
Stop(b) ==
    /\ budget.stops > 0
    /\ run[b].pc /= "idle"
    /\ run' = [run EXCEPT ![b] = Idle]
    /\ guard' = Drop(b)
    /\ flight' = IF Fault = "HeldFlight" THEN flight ELSE Leave(b)
    /\ budget' = [budget EXCEPT !.stops = @ - 1]
    /\ UNCHANGED <<receipt, stream, pub, inbox, saved, torn, taken, robbed>>

(* What was sent to the publisher goes with it. It may have removed the stream already. *)
StopPublisher ==
    /\ budget.stops > 0
    /\ pub.pc /= "idle" \/ inbox /= {}
    /\ \/ UNCHANGED stream
       \/ pub.pc \in {"settle", "fail"} /\ stream' = [stream EXCEPT ![pub.ticket.slot] = NoStream]
    /\ pub' = Resting
    /\ inbox' = {}
    /\ guard' = Drop(Publisher)
    /\ flight' = Leave(Publisher)
    /\ budget' = [budget EXCEPT !.stops = @ - 1]
    /\ UNCHANGED <<receipt, run, saved, torn, taken, robbed>>

Damage ==
    /\ budget.damage > 0
    /\ \E s \in Slots : stream[s].size = "whole" /\ stream' = [stream EXCEPT ![s].size = "part"]
    /\ budget' = [budget EXCEPT !.damage = @ - 1]
    /\ UNCHANGED <<receipt, guard, flight, run, pub, inbox, saved, torn, taken, robbed>>

----------------------------------------------------------------------------
Step(b) == \/ Fly(b) \/ Built(b) \/ Reserve(b) \/ Take(b) \/ Stage(b) \/ Queue(b) \/ Send(b)
           \/ Undo(b) \/ End(b)
Publish == Receive \/ Join \/ Read \/ Commit \/ Settle

Next ==
    \/ \E b \in Builds : Ask(b) \/ Step(b) \/ Stop(b)
    \/ \E s \in Slots : Age(s) \/ Sweep(s)
    \/ Publish \/ StopPublisher \/ Damage

Spec == Init /\ [][Next]_vars

Progress ==
    /\ Spec
    /\ \A b \in Builds : WF_vars(Step(b)) /\ SF_vars(Fly(b)) /\ SF_vars(Reserve(b) /\ run'[b].pc = "take")
    /\ WF_vars(Publish)
    /\ \A s \in Slots : (Fault /= "Forever" => WF_vars(Age(s))) /\ SF_vars(Sweep(s))

----------------------------------------------------------------------------
(* Nobody's stream is removed or written over while they need it. *)
HeldSlotsStay == ~taken

(* Only one build's whole stream is saved. *)
SavedIsWhole == ~torn

(* A receipt that says a build was saved is right. *)
ReceiptsAreTrue == \A s \in Slots : receipt[s].state = "saved" => receipt[s].by \in saved

(* A ticket settles the receipt that was written for it and no other. *)
OwnReceipt == ~robbed

(* A build that asked is answered, and a slot is never lost to somebody who died. *)
Answered == \A b \in Builds : run[b].pc = "wait" ~> run[b].pc = "idle"
SlotsComeFree == \A s \in Slots : receipt[s].state = "queued" ~> receipt[s].state /= "queued"

Alike == Permutations(Builds) \cup Permutations(Slots)

----------------------------------------------------------------------------
(* Each is false somewhere, so the laws above are not true of an empty world. *)
NeverFull == ~\E b \in Builds : run[b].pc = "reserve" /\ \A s \in Slots : ~Spare(s)
NeverLate == ~(inbox /= {} /\ \A t \in inbox : receipt[t.slot].state = "dropped")
NeverLeftover == ~\E s \in Slots : guard[s] = NONE /\ stream[s].size = "part" /\ receipt[s].state = "none"
NeverOvertaken == ~\E t \in inbox : receipt[t.slot].stamp > t.stamp

(* The gap in the handoff: a build has left, the publisher has not joined its flight yet, and
   another build with the key starts over. It costs that build's time and nothing else. *)
NeverRepeated == ~\E b \in Builds : /\ run[b].pc = "build"
                                    /\ Cardinality(Keys) = 1
                                    /\ inbox /= {}
=============================================================================
