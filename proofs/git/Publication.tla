--------------------------- MODULE Publication ---------------------------
EXTENDS Naturals
CONSTANT Fault

Writers == {"A", "B"}
Terminal == {"ack", "conflict"}
Holding == {"locked", "checked", "written", "synced"}

VARIABLES pc, expected, objects, lock, ref, durable, synced, crashed, lost, stale
vars == <<pc, expected, objects, lock, ref, durable, synced, crashed, lost, stale>>
history == <<expected, crashed, lost>>
disk == <<objects, lock, ref, durable, synced>>
Go(w, p) == pc' = [pc EXCEPT ![w] = p]

Init ==
    /\ pc = [w \in Writers |-> "new"]
    /\ expected \in {[w \in Writers |-> "base"], [w \in Writers |-> IF w = "A" THEN "old" ELSE "base"]}
    /\ objects = {"base"} /\ lock \in {{}, {"external"}}
    /\ ref = "base" /\ durable = ref /\ synced = {"base"}
    /\ crashed = FALSE /\ lost = FALSE /\ stale = FALSE

Persist(w) ==
    /\ pc[w] = "new" /\ Go(w, "ready")
    /\ objects' = IF Fault = "Objects" THEN objects ELSE objects \cup {w}
    /\ UNCHANGED <<lock, ref, durable, synced, history, stale>>

Acquire(w) ==
    /\ pc[w] = "ready" /\ (lock = {} \/ Fault = "Exclusive")
    /\ Go(w, "locked") /\ lock' = lock \cup {w}
    /\ UNCHANGED <<objects, ref, durable, synced, history, stale>>

Check(w) ==
    /\ pc[w] = "locked"
    /\ IF ref = expected[w] \/ Fault = "Expected"
       THEN Go(w, "checked") /\ UNCHANGED lock
       ELSE Go(w, "conflict") /\ lock' = lock \ {w}
    /\ UNCHANGED <<objects, ref, durable, synced, history, stale>>

Write(w) ==
    /\ pc[w] = "checked" /\ Go(w, "written")
    /\ UNCHANGED <<disk, history, stale>>

SyncFile(w) ==
    /\ pc[w] = "written" /\ Go(w, "synced")
    /\ synced' = IF Fault = "File" THEN synced ELSE synced \cup {w}
    /\ UNCHANGED <<objects, lock, ref, durable, history, stale>>

Rename(w) ==
    /\ pc[w] = "synced" /\ Go(w, "renamed")
    /\ ref' = IF Fault = "Atomic" THEN "partial" ELSE w
    /\ lock' = lock \ {w} /\ stale' = (stale \/ ref # expected[w])
    /\ UNCHANGED <<objects, durable, synced, history>>

SyncParent(w) ==
    /\ pc[w] \in {"renamed", "observed"} /\ Go(w, "reply")
    /\ durable' = IF (Fault = "Parent" /\ pc[w] = "renamed")
                     \/ (Fault = "Recovery" /\ pc[w] = "observed")
                  THEN durable ELSE ref
    /\ UNCHANGED <<objects, lock, ref, synced, history, stale>>

Reply(w) ==
    /\ pc[w] = "reply" /\ Go(w, "ack")
    /\ UNCHANGED <<disk, history, stale>>

\* Stopping a process never unlinks a lock, even its own.
Interrupt(w) ==
    /\ ~lost /\ pc[w] \notin Terminal \cup {"new", "uncertain"}
    /\ lost' = TRUE /\ Go(w, "uncertain")
    /\ UNCHANGED <<disk, expected, crashed, stale>>

PowerLoss ==
    /\ ~crashed /\ crashed' = TRUE
    /\ \E name \in {durable, ref} :
        /\ ref' = IF name \in synced THEN name ELSE "partial"
        /\ durable' = ref'
        /\ lock' \in (SUBSET lock) \cup (IF name # ref THEN {{ref}} ELSE {})
    /\ pc' = [w \in Writers |-> IF pc[w] \in Terminal \cup {"new"} THEN pc[w] ELSE "uncertain"]
    /\ UNCHANGED <<objects, synced, expected, lost, stale>>

Reconcile(w) ==
    /\ pc[w] = "uncertain"
    /\ Go(w, IF Fault = "Blind" THEN "ready"
             ELSE IF ref = w THEN "observed"
             ELSE IF ref = expected[w] THEN "ready" ELSE "conflict")
    /\ UNCHANGED <<disk, history, stale>>

Next ==
    \/ PowerLoss
    \/ \E w \in Writers :
        \/ Persist(w) \/ Acquire(w) \/ Check(w) \/ Write(w) \/ SyncFile(w)
        \/ Rename(w) \/ SyncParent(w) \/ Reply(w) \/ Interrupt(w) \/ Reconcile(w)

Spec == Init /\ [][Next]_vars
Intact == {ref, durable} \subseteq Writers \cup {"base"}
Reachable == {ref, durable} \subseteq objects
Conditional == ~stale
Acknowledged == \A w \in Writers : pc[w] = "ack" => durable = w /\ ref = w /\ w \in objects
Reconciled == \A w \in Writers : pc[w] = "conflict" => ref # w
NoOvertake == \A w \in Writers : pc[w] \in Holding => lock = {w}

=============================================================================
