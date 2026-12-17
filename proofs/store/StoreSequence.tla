-------------------------- MODULE StoreSequence ---------------------------
EXTENDS Naturals, FiniteSets
CONSTANT Mutant
VARIABLES disk, head, issued, live, phase, built, base, rounded, erased,
          restarted, recovered, stale
vars == <<disk, head, issued, live, phase, built, base, rounded, erased,
          restarted, recovered, stale>>
Old == 1
New == 5
Mine == 2
Other == 4
Init ==
    /\ issued = [c \in {Mine, Other} |-> IF c = Mine THEN 1 ELSE 0]
    /\ live = {0}
    /\ disk = [id |-> Old, owner |-> Mine, cells |-> issued, rows |-> live]
    /\ head = disk /\ phase = "serve" /\ built = {} /\ base = 0
    /\ rounded = FALSE /\ erased = FALSE /\ restarted = FALSE /\ recovered = FALSE /\ stale = FALSE

Write(c) ==
    /\ issued[c] < (IF c = Mine THEN 3 ELSE 1)
    /\ issued' = [issued EXCEPT ![c] = @ + 1]
    /\ live' = IF c = Mine THEN live \cup {issued[c]} ELSE live
    /\ disk' = [disk EXCEPT !.cells[c] = @ + 1, !.rows = live']
    /\ head' = disk'
    /\ UNCHANGED <<phase, built, base, rounded, erased, restarted, recovered, stale>>
Erase ==
    /\ \E k \in live : live' = live \ {k}
    /\ disk' = [disk EXCEPT !.rows = live'] /\ head' = disk'
    /\ UNCHANGED <<issued, phase, built, base, rounded, erased, restarted, recovered, stale>>
Build ==
    /\ phase = "serve" /\ head.id = Old /\ phase' = "ready"
    /\ built' = head.rows /\ base' = head.cells[Mine] /\ rounded' = FALSE /\ erased' = FALSE
    /\ UNCHANGED <<disk, head, issued, live, restarted, recovered, stale>>
Round ==
    /\ phase = "ready" /\ rounded' = (rounded \/ built # head.rows)
    /\ built' = IF Mutant = "lost_delete" THEN built \cup head.rows ELSE head.rows
    /\ UNCHANGED <<disk, head, issued, live, phase, base, erased, restarted, recovered, stale>>
Fence ==
    /\ phase = "ready" /\ phase' = "paused"
    /\ erased' = (issued[Mine] > base /\ issued[Mine]-1 \notin live)
    /\ built' = IF Mutant = "lost_delete" THEN built \cup head.rows ELSE head.rows
    /\ UNCHANGED <<disk, head, issued, live, base, rounded, restarted, recovered, stale>>
NextFree == CHOOSE n \in 0..3 : (\A k \in built : k < n) /\ (n = 0 \/ n-1 \in built)
Publish ==
    /\ phase = "paused" /\ phase' = "durable"
    /\ disk' = [id |-> New, rows |-> built,
                owner |-> IF Mutant = "crossed" THEN Other ELSE Mine,
                cells |-> [head.cells EXCEPT ![Mine] =
                    CASE Mutant = "snapshot" -> base
                      [] Mutant = "maximum" -> NextFree
                      [] OTHER -> @]]
    /\ UNCHANGED <<head, issued, live, built, base, rounded, erased, restarted, recovered, stale>>
Recover(crash) ==
    /\ phase' = "serve" /\ head' = disk
    /\ restarted' = (restarted \/ (crash /\ phase = "paused"))
    /\ recovered' = (recovered \/ (crash /\ phase = "durable"))
    /\ UNCHANGED <<disk, issued, live, built, base, rounded, erased, stale>>
OldHandle ==
    /\ phase = "serve" /\ head.id = New /\ stale' = TRUE
    /\ disk' = IF Mutant = "late" THEN [disk EXCEPT !.cells[Mine] = @ + 1] ELSE disk
    /\ head' = disk'
    /\ UNCHANGED <<issued, live, phase, built, base, rounded, erased, restarted, recovered>>
Next ==
    \/ (phase \in {"serve", "ready"} /\ (Write(Mine) \/ Write(Other) \/ Erase))
    \/ Build \/ Round \/ Fence \/ Publish \/ OldHandle \/ Recover(TRUE)
    \/ (phase \in {"ready", "paused", "durable"} /\ Recover(FALSE))
    \/ (Mutant = "unfenced" /\ phase = "paused" /\ Write(Mine))
Spec == Init /\ [][Next]_vars
CutSafe ==
    /\ disk.cells = issued /\ disk.rows = live /\ disk.owner = Mine
    /\ IF phase = "durable" THEN head.id = Old /\ disk.id = New ELSE head = disk
    /\ stale => disk.id = New
NoSequenceRecovery ==
    ~(restarted /\ rounded /\ erased /\ recovered /\ stale /\ issued[Other] = 1)
=============================================================================
