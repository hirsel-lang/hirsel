-------------------------- MODULE CompilerHistory --------------------------
(* The saved history, one file that several commands read and append to. README.md maps each
   action to the compiler.

   A file is two slots and the cells after them. A save appends its page, then the index that
   names every page, then writes the slot that names the index. The slot it writes is the one the
   current root does not use. A cell is written whole or left as junk. *)
EXTENDS Integers, Sequences, FiniteSets, TLC

CONSTANTS Fault, Commands, Targets, MaxSaves, MaxStops, MaxDamage, MaxSwaps, MaxCuts

NONE == "none"

VARIABLES
    files,      \* every file the name has stood for, by inode
    now,        \* the inode the name stands for
    lock,       \* the command holding each inode's lock
    cmd,        \* each command's process
    swap,       \* the compaction
    disk,       \* what a power cut cannot take back
    truth,      \* the version of each target that was saved last and not lost to damage
    top,        \* the generation of the last finished save
    fresh,      \* the saves, and the renames to an empty file, since the disk caught up
    fell,       \* whether a finished save had no greater generation than the one before it
    wrong,      \* whether a reader was given bytes its index does not name
    forgot,     \* whether a power cut took more than the saves since the disk caught up
    made,
    budget

vars == <<files, now, lock, cmd, swap, disk, truth, top, fresh, fell, wrong, forgot, made, budget>>
ghosts == <<truth, top, fell>>

Inodes == 1 .. 1 + MaxSwaps + MaxDamage + MaxCuts

----------------------------------------------------------------------------
(* Files *)

NoRow == [v |-> 0, at |-> 0]
NoRows == [t \in Targets |-> NoRow]
Junk == [kind |-> "junk"]
Damaged == [kind |-> "damaged"]
Page(t, v) == [kind |-> "page", t |-> t, v |-> v]
Index(gen, rows) == [kind |-> "index", gen |-> gen, rows |-> rows]

Slot(gen, at, rows) == [gen |-> gen, at |-> at, rows |-> rows, whole |-> TRUE]
NoSlot == [gen |-> 0, at |-> 0, rows |-> NoRows, whole |-> FALSE]
Torn(gen) == [NoSlot EXCEPT !.gen = gen]

NoSlotPair == <<NoSlot, NoSlot>>
Blank == [slots |-> NoSlotPair, cells |-> <<>>]
SlotOf(gen) == ((gen - 1) % 2) + 1

Put(cells, i, c) == IF i <= Len(cells) THEN [cells EXCEPT ![i] = c] ELSE Append(cells, c)

(* The digest covers the index, not the pages. An empty root has no index. *)
Opens(f, i) ==
    LET s == f.slots[i]
    IN /\ s.whole
       /\ \/ Fault = "Unsealed"
          \/ s.at = 0 /\ s.rows = NoRows
          \/ s.at > 0 /\ s.at <= Len(f.cells) /\ f.cells[s.at] = Index(s.gen, s.rows)

Root(f) ==
    LET first == IF f.slots[1].gen >= f.slots[2].gen THEN 1 ELSE 2
    IN IF Opens(f, first) THEN f.slots[first]
       ELSE IF Opens(f, 3 - first) /\ Fault /= "Newest" THEN f.slots[3 - first]
       ELSE NoSlot

Holds(f, t, row) == row.at <= Len(f.cells) /\ f.cells[row.at] = Page(t, row.v)

Current == files[now]

----------------------------------------------------------------------------
Idle == [pc |-> "idle", kind |-> "none", t |-> CHOOSE t \in Targets : TRUE, v |-> 0, f |-> 0,
         root |-> NoSlot, rows |-> NoRows]
NoSwap == [pc |-> "idle", f |-> 0, root |-> NoSlot, copy |-> Blank, rows |-> NoRows]

Init ==
    /\ files = [i \in Inodes |-> Blank]
    /\ now = 1
    /\ lock = [i \in Inodes |-> NONE]
    /\ cmd = [c \in Commands |-> Idle]
    /\ swap = NoSwap
    /\ disk = [files |-> files, now |-> 1]
    /\ truth = [t \in Targets |-> 0]
    /\ top = 0
    /\ fresh = [saves |-> 0, renames |-> 0]
    /\ fell = FALSE
    /\ wrong = FALSE
    /\ forgot = FALSE
    /\ made = 1
    /\ budget = [saves |-> MaxSaves, stops |-> MaxStops, damage |-> MaxDamage,
                 swaps |-> MaxSwaps, cuts |-> MaxCuts]

Go(c, pc) == cmd' = [cmd EXCEPT ![c].pc = pc]
Release(c) == [i \in Inodes |-> IF lock[i] = c THEN NONE ELSE lock[i]]

Save(c) ==
    /\ cmd[c].pc = "idle"
    /\ budget.saves > 0
    /\ \E t \in Targets :
        cmd' = [cmd EXCEPT ![c] = [Idle EXCEPT !.pc = "open", !.kind = "save", !.t = t,
                                               !.v = MaxSaves - budget.saves + 1]]
    /\ budget' = [budget EXCEPT !.saves = @ - 1]
    /\ UNCHANGED <<files, now, lock, swap, disk, ghosts, fresh, wrong, forgot, made>>

(* A reader keeps the file and the index it opened, whatever is saved meanwhile. *)
Look(c) ==
    /\ cmd[c].pc = "idle"
    /\ Root(Current).rows /= NoRows
    /\ cmd' = [cmd EXCEPT ![c] = [Idle EXCEPT !.pc = "read", !.kind = "read", !.f = now,
                                              !.root = Root(Current)]]
    /\ UNCHANGED <<files, now, lock, swap, disk, ghosts, fresh, wrong, forgot, made, budget>>

(* A page that does not have the digest its index gives is no answer, and the reader has it taken
   out of the history. *)
Read(c) ==
    LET p == cmd[c]
    IN /\ p.pc = "read"
       /\ \E t \in Targets :
            /\ p.root.rows[t] /= NoRow
            /\ IF Holds(files[p.f], t, p.root.rows[t])
               THEN cmd' = [cmd EXCEPT ![c] = Idle] /\ UNCHANGED wrong
               ELSE IF Fault = "Unverified"
               THEN cmd' = [cmd EXCEPT ![c] = Idle] /\ wrong' = TRUE
               ELSE /\ cmd' = [cmd EXCEPT ![c] = [Idle EXCEPT !.pc = "open", !.kind = "reject",
                                                    !.t = t, !.v = p.root.rows[t].v]]
                    /\ UNCHANGED wrong
       /\ UNCHANGED <<files, now, lock, swap, disk, ghosts, fresh, forgot, made, budget>>

Open(c) ==
    /\ cmd[c].pc = "open"
    /\ cmd' = [cmd EXCEPT ![c].pc = "lock", ![c].f = now]
    /\ UNCHANGED <<files, now, lock, swap, disk, ghosts, fresh, wrong, forgot, made, budget>>

(* What a save appends to, once it holds the lock of the file the name still stands for. *)
Lock(c) ==
    LET p == cmd[c]
        root == Root(files[p.f])
        gone == root.rows[p.t].v /= p.v \/ Holds(files[p.f], p.t, root.rows[p.t])
        rows == IF p.kind = "save"
                THEN [root.rows EXCEPT ![p.t] = [v |-> p.v, at |-> root.at + 1]]
                ELSE IF Fault = "Wipe" THEN NoRows
                ELSE [root.rows EXCEPT ![p.t] = NoRow]
        next == IF p.kind = "save"
                THEN IF Fault = "Unsealed" THEN "slot" ELSE "page"
                ELSE IF rows = NoRows THEN "empty" ELSE "index"
    IN /\ p.pc = "lock"
       /\ lock[p.f] = NONE \/ Fault = "Unlocked"
       /\ IF p.f /= now /\ Fault /= "Renamed"
          THEN Go(c, "open") /\ UNCHANGED lock
          ELSE IF p.kind = "reject" /\ gone /\ Fault /= "Blind"
          THEN cmd' = [cmd EXCEPT ![c] = Idle] /\ UNCHANGED lock
          ELSE /\ lock' = [lock EXCEPT ![p.f] = c]
               /\ cmd' = [cmd EXCEPT ![c].pc = next, ![c].root = root, ![c].rows = rows]
       /\ UNCHANGED <<files, now, swap, disk, ghosts, fresh, wrong, forgot, made, budget>>

----------------------------------------------------------------------------
(* The three writes of a save. `Written` is the file after one of them. *)

PageAt(p) == IF Fault = "InPlace" /\ p.root.rows[p.t] /= NoRow
             THEN p.root.rows[p.t].at ELSE p.root.at + 1
IndexAt(p) == p.root.at + (IF p.kind = "save" THEN 2 ELSE 1)
Gen(p) == p.root.gen + 1
Into(p) == IF Fault = "SameSlot" /\ p.root.gen > 0 THEN SlotOf(p.root.gen) ELSE SlotOf(Gen(p))

Written(p, whole) ==
    LET f == files[p.f]
    IN CASE p.pc = "page" ->
                [f EXCEPT !.cells = Put(@, PageAt(p), IF whole THEN Page(p.t, p.v) ELSE Junk)]
         [] p.pc = "index" ->
                [f EXCEPT !.cells = Put(@, IndexAt(p), IF whole THEN Index(Gen(p), p.rows) ELSE Junk)]
         [] p.pc = "slot" ->
                [f EXCEPT !.slots[Into(p)] =
                    IF whole THEN Slot(Gen(p), IndexAt(p), p.rows) ELSE Torn(Gen(p))]

(* A save has finished once it returns. Only a page that is damaged may be missing after it. *)
Finished(p, gen) ==
    /\ top' = gen
    /\ fell' = (fell \/ gen <= top)
    /\ truth' = IF p.kind = "save" THEN [truth EXCEPT ![p.t] = p.v]
                ELSE IF truth[p.t] = p.v THEN [truth EXCEPT ![p.t] = 0]
                ELSE truth

Write(c) ==
    LET p == cmd[c]
        order == IF Fault = "Unsealed" THEN <<"slot", "page", "index">> ELSE <<"page", "index", "slot">>
        i == CHOOSE i \in 1 .. 3 : order[i] = p.pc
        last == i = 3
    IN /\ p.pc \in {"page", "index", "slot"}
       /\ files' = [files EXCEPT ![p.f] = Written(p, TRUE)]
       /\ IF last
          THEN /\ cmd' = [cmd EXCEPT ![c] = Idle]
               /\ lock' = Release(c)
               /\ Finished(p, Gen(p))
               /\ fresh' = [fresh EXCEPT !.saves = @ + 1]
          ELSE Go(c, order[i + 1]) /\ UNCHANGED <<lock, ghosts, fresh>>
       /\ UNCHANGED <<now, swap, disk, wrong, forgot, made, budget>>

(* A history with nothing left in it is a new file under the old name. *)
Empty(c) ==
    LET p == cmd[c]
        gen == IF Fault = "Restart" THEN 1 ELSE Gen(p)
    IN /\ p.pc = "empty"
       /\ made < Cardinality(Inodes)
       /\ made' = made + 1
       /\ files' = [files EXCEPT ![made + 1] = [Blank EXCEPT !.slots[SlotOf(gen)] = Slot(gen, 0, NoRows)]]
       /\ now' = made + 1
       /\ cmd' = [cmd EXCEPT ![c] = Idle]
       /\ lock' = Release(c)
       /\ Finished(p, gen)
       /\ fresh' = [fresh EXCEPT !.renames = @ + 1]
       /\ UNCHANGED <<swap, disk, wrong, forgot, budget>>

----------------------------------------------------------------------------
(* Compaction copies the pages without the lock, and what was saved meanwhile under it. *)

Copied(f, copy, rows, wanted) ==
    LET RECURSIVE Each(_, _, _)
        Each(todo, cells, at) ==
            IF todo = {} THEN [cells |-> cells, rows |-> at]
            ELSE LET t == CHOOSE t \in todo : TRUE
                 IN Each(todo \ {t}, Append(cells, f.cells[rows[t].at]),
                         [at EXCEPT ![t] = [v |-> rows[t].v, at |-> Len(cells) + 1]])
    IN Each(wanted, copy.cells, copy.rows)

Stage ==
    LET root == Root(Current)
        live == {t \in Targets : root.rows[t] /= NoRow}
        copy == Copied(Current, [cells |-> <<>>, rows |-> NoRows], root.rows, live)
    IN /\ swap.pc = "idle"
       /\ budget.swaps > 0
       /\ live /= {}
       /\ swap' = [pc |-> "staged", f |-> now, root |-> root, rows |-> copy.rows,
                   copy |-> [Blank EXCEPT !.cells = copy.cells]]
       /\ budget' = [budget EXCEPT !.swaps = @ - 1]
       /\ UNCHANGED <<files, now, lock, cmd, disk, ghosts, fresh, wrong, forgot, made>>

Relock ==
    /\ swap.pc = "staged"
    /\ lock[swap.f] = NONE \/ Fault = "SwapUnlocked"
    /\ IF now /= swap.f
       THEN swap' = NoSwap /\ UNCHANGED lock
       ELSE LET root == IF Fault = "Stale" THEN swap.root ELSE Root(files[swap.f])
                late == {t \in Targets : root.rows[t] /= NoRow /\ root.rows[t] /= swap.root.rows[t]}
                kept == [t \in Targets |-> IF root.rows[t] = NoRow THEN NoRow ELSE swap.rows[t]]
                copy == Copied(files[swap.f], [cells |-> swap.copy.cells, rows |-> kept], root.rows, late)
                at == Len(copy.cells) + 1
                file == [slots |-> [NoSlotPair EXCEPT ![SlotOf(root.gen)] = Slot(root.gen, at, copy.rows)],
                         cells |-> Append(copy.cells, Index(root.gen, copy.rows))]
            IN /\ swap' = [swap EXCEPT !.pc = "rename", !.copy = file]
               /\ lock' = IF Fault = "SwapUnlocked" THEN lock ELSE [lock EXCEPT ![swap.f] = "swap"]
    /\ UNCHANGED <<files, now, cmd, disk, ghosts, fresh, wrong, forgot, made, budget>>

(* The copy is on disk before the history's name goes to it. *)
Rename ==
    /\ swap.pc = "rename"
    /\ made' = made + 1
    /\ files' = [files EXCEPT ![made + 1] = swap.copy]
    /\ disk' = IF Fault = "Unsynced" THEN disk ELSE [disk EXCEPT !.files[made + 1] = swap.copy]
    /\ now' = made + 1
    /\ swap' = NoSwap
    /\ lock' = Release("swap")
    /\ UNCHANGED <<cmd, ghosts, fresh, wrong, forgot, budget>>

----------------------------------------------------------------------------
(* A command is killed, or its write fails and it gives up. Either way its lock goes, and the
   write it was in may have left junk. *)
Stop(c) ==
    LET p == cmd[c]
    IN /\ budget.stops > 0
       /\ p.pc /= "idle"
       /\ \/ UNCHANGED files
          \/ /\ p.pc \in {"page", "index", "slot"}
             /\ files' = [files EXCEPT ![p.f] = Written(p, FALSE)]
       /\ cmd' = [cmd EXCEPT ![c] = Idle]
       /\ lock' = IF Fault = "HeldLock" THEN lock ELSE Release(c)
       /\ budget' = [budget EXCEPT !.stops = @ - 1]
       /\ UNCHANGED <<now, swap, disk, ghosts, fresh, wrong, forgot, made>>

StopSwap ==
    /\ budget.stops > 0
    /\ swap.pc /= "idle"
    /\ swap' = NoSwap
    /\ lock' = Release("swap")
    /\ budget' = [budget EXCEPT !.stops = @ - 1]
    /\ UNCHANGED <<files, now, cmd, disk, ghosts, fresh, wrong, forgot, made>>

Damage ==
    /\ budget.damage > 0
    /\ \E t \in Targets :
        LET row == Root(Current).rows[t]
        IN /\ row /= NoRow
           /\ Holds(Current, t, row)
           /\ files' = [files EXCEPT ![now].cells[row.at] = Damaged]
    /\ budget' = [budget EXCEPT !.damage = @ - 1]
    /\ UNCHANGED <<now, lock, cmd, swap, disk, ghosts, fresh, wrong, forgot, made>>

----------------------------------------------------------------------------
(* Only a compaction's copy is synced. The disk catches up when it likes, and a power cut may keep, undo or
   tear every write since, each on its own. *)

CatchUp ==
    /\ budget.cuts > 0
    /\ disk /= [files |-> files, now |-> now]
    /\ disk' = [files |-> files, now |-> now]
    /\ fresh' = [saves |-> 0, renames |-> 0]
    /\ UNCHANGED <<files, now, lock, cmd, swap, ghosts, wrong, forgot, made, budget>>

Survivors(f, g) ==
    LET was(i) == IF i <= Len(g.cells) THEN g.cells[i] ELSE Junk
        cell(i) == IF was(i) = f.cells[i] THEN {f.cells[i]} ELSE {f.cells[i], was(i), Junk}
        slot(i) == IF f.slots[i] = g.slots[i] THEN {f.slots[i]}
                   ELSE {f.slots[i], g.slots[i], Torn(f.slots[i].gen)}
        n == Len(f.cells)
    IN {[slots |-> <<a, b>>, cells |-> s] :
            a \in slot(1), b \in slot(2),
            s \in {s \in [1 .. n -> UNION {cell(i) : i \in 1 .. n}] : \A i \in 1 .. n : s[i] \in cell(i)}}

PowerCut ==
    /\ budget.cuts > 0
    /\ \E at \in {now, disk.now} : \E f \in Survivors(files[at], disk.files[at]) :
        LET kept == Root(disk.files[disk.now])
            root == Root(f)
        IN /\ files' = [files EXCEPT ![at] = f]
           /\ now' = at
           /\ top' = root.gen
           /\ truth' = [t \in Targets |->
                          IF root.rows[t] /= NoRow /\ Holds(f, t, root.rows[t]) THEN root.rows[t].v ELSE 0]
           /\ disk' = [files |-> files', now |-> at]
           /\ forgot' = (forgot \/ /\ fresh.saves <= 1 /\ fresh.renames = 0
                                   /\ \/ root.gen < kept.gen
                                      \/ \E t \in Targets :
                                            /\ root.rows[t] = kept.rows[t]
                                            /\ root.rows[t] /= NoRow
                                            /\ Holds(disk.files[at], t, root.rows[t])
                                            /\ ~Holds(f, t, root.rows[t]))
    /\ cmd' = [c \in Commands |-> Idle]
    /\ swap' = NoSwap
    /\ lock' = [i \in Inodes |-> NONE]
    /\ fresh' = [saves |-> 0, renames |-> 0]
    /\ budget' = [budget EXCEPT !.cuts = @ - 1]
    /\ UNCHANGED <<fell, wrong, made>>

----------------------------------------------------------------------------
Step(c) == Read(c) \/ Open(c) \/ Lock(c) \/ Write(c) \/ Empty(c)
Swapping == Relock \/ Rename

Next ==
    \/ \E c \in Commands : Save(c) \/ Look(c) \/ Step(c) \/ Stop(c)
    \/ Stage \/ Swapping \/ StopSwap \/ Damage \/ CatchUp \/ PowerCut

Spec == Init /\ [][Next]_vars

Progress ==
    /\ Spec
    /\ \A c \in Commands : WF_vars(Step(c)) /\ SF_vars(Lock(c))
    /\ WF_vars(Swapping) /\ SF_vars(Relock)

----------------------------------------------------------------------------
(* The history always opens at the last save that finished. *)
RootStays == Root(Current).gen = top

(* What was saved stays named until a later save of its target, or damage to its own page. *)
TargetsStay == \A t \in Targets : truth[t] /= 0 => Root(Current).rows[t].v = truth[t]

(* No save writes over a page that the history names. *)
PagesStay ==
    \A t \in Targets :
        LET row == Root(Current).rows[t]
        IN row /= NoRow /\ ~Holds(Current, t, row)
              => budget.cuts < MaxCuts \/ Current.cells[row.at] = Damaged

(* A reader is given the page its index names, or nothing. *)
ReadsAreWhole == ~wrong

GenerationsRise == ~fell

(* A power cut takes back no more than the one save that the disk had not caught up with. *)
CutsKeepTheRoot == ~forgot

Ends == \A c \in Commands : cmd[c].pc \notin {"idle", "read"} ~> cmd[c].pc = "idle"

Alike == Permutations(Commands)

----------------------------------------------------------------------------
(* Each is false somewhere, so the laws above are not true of an empty world. *)
NeverTorn == ~\E i \in 1 .. 2 : ~Current.slots[i].whole /\ Current.slots[i].gen > top /\ top > 0
NeverSpared == ~(top > MaxSaves - budget.saves /\ \E t \in Targets : truth[t] /= 0)
NeverResaved == ~\E c \in Commands :
                    /\ cmd[c].pc = "lock" /\ cmd[c].kind = "reject"
                    /\ truth[cmd[c].t] > cmd[c].v
NeverMoved == ~\E c \in Commands : cmd[c].pc = "lock" /\ cmd[c].f /= now
NeverLate == ~(swap.pc = "rename" /\ Root(swap.copy).gen > swap.root.gen)

(* The disk had caught up with a root, and a power cut left none: two saves use both slots. *)
NeverForgotten == ~(budget.cuts < MaxCuts /\ top = 0 /\ budget.saves = 0)
=============================================================================
