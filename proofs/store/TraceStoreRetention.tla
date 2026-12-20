------------------------- MODULE TraceStoreRetention -------------------------
(*
 * Trace validation of the Store crash sim against StoreRetention. The trace is the NDJSON
 * test_store_retention_trace prints (core/programs/store/
 * store_retention_trace_laws.hirsel), with pack sequence numbers renumbered
 * 1..n in sequence order by proofs/gate/check/store.hirsel, which also writes
 * the cfg.
 *
 * Each row must be one model action whose result equals what the sim observed:
 *   write    Write: main has Hot pages again;
 *   cut      Cut(op, sel, dr, pg) for some arguments: the published generation's
 *            residency, listed class-3/4 packs and the packs its deferred-free
 *            rows name equal the row's (publication), and the cut leaves the
 *            row's files plus the ones the call removed;
 *   remove   RemoveFile(p), matched apart from the cut that preceded it
 *            (removal): p is delisted and no Snapshot lease names it;
 *   capture  Capture, leasing exactly the row's packs;
 *   drop     DropSnap of a Snapshot that leased the row's packs;
 *   fork     no model action: a live-head fork of main that is journaled and
 *            synced, not published. The trace remembers it (jr) with main's head
 *            roots, which the child shares; the next cut must publish it as
 *            Cut("fork") over those same roots. A journal sync is never a
 *            publication: gen is unchanged until that cut.
 *   reopen   Crash, then the installed lists and files open left.
 * Cut and reopen rows carry every live head and the class-3/4 packs its tree
 * reaches, walked from the pack files. At a cut (a publication) main's reach
 * must equal the Cold packs of the published main roots, and the child is
 * present exactly when the generation has a fork row, reaching the Cold packs
 * of the published child roots. At a reopen the heads are what open recovered:
 * main's journaled head, and the child if it is published or journaled.
 * The model's own Cut decides whether a cut may retire a pack; nothing in a row
 * says why the store did what it did, so the store's idle decision cannot
 * certify itself. A write row is main's first commit since the last cut: one
 * Write of the model's one key, which stands for the whole tree (NKeys = 1);
 * Init's Hot head stands for the table before the trace starts.
 *
 * The trace conforms iff TLC reports TraceUnfinished violated (l passed the
 * last row). Otherwise the deepest state matched rows 1..depth-1 and row
 * `depth` is the first row no model action admits; the checker names it.
 *)
EXTENDS StoreRetention, Json, IOUtils

TraceFile ==
    IF "TRACE_FILE" \in DOMAIN IOEnv THEN IOEnv.TRACE_FILE ELSE "traces/retention-trace-green.ndjson"

TraceLog == ndJsonDeserialize(TraceFile)

VARIABLES l, jr   \* jr: the journaled, unpublished live-head fork, if any

traceVars == <<vars, l, jr>>

NoJr == [on |-> FALSE, refs |-> MemRefs]

Row == TraceLog[l]

Set(s) == {s[i] : i \in DOMAIN s}

\* The packs a generation's deferred-free rows name.
QueuePacks(g) == {r.p : r \in {q \in g.queue : q.k = "C"}}

\* The packs a head's roots reach: its Cold frames (NKeys = 1 stands for the tree).
ColdPacks(refs) == {refs[x].p : x \in {k \in Keys : refs[k].k = "C"}}

\* The row's heads in slot order: main first, every other one is the child.
\* Each matches its packs; the child is present iff childOn.
HeadsAre(mainRefs, childOn, childRefs) ==
    LET hs == Row.heads
    IN /\ Len(hs) >= 1 /\ Set(hs[1].packs) = ColdPacks(mainRefs)
       /\ Len(hs) = IF childOn THEN 2 ELSE 1
       /\ \A i \in 2..Len(hs) : Set(hs[i].packs) = ColdPacks(childRefs)

TraceInit ==
    /\ Init
    /\ l = 1
    /\ jr = NoJr

\* A cut publishes a journaled fork: it is Cut("fork") over the roots the fork
\* row saw, and no cut leaves it unpublished.
MatchCut ==
    /\ Row.kind = "cut"
    /\ \E op \in Ops, sel \in {0} \cup Packs, dr \in BOOLEAN, pg \in BOOLEAN :
        /\ Cut(op, sel, dr, pg)
        /\ jr.on => (op = "fork" /\ head.refs = jr.refs)
    /\ jr' = NoJr
    /\ HeadsAre(gen'.hrefs, gen'.fork.on, gen'.fork.refs)
    /\ gen'.hres = Row.hres
    /\ gen'.listed = Set(Row.listed)
    /\ QueuePacks(gen') = Set(Row.queue)
    /\ files' = Set(Row.files) \cup Set(Row.removed)
    /\ l' = l + 1

MatchRemove ==
    /\ Row.kind = "remove"
    /\ RemoveFile(Row.pack)
    /\ l' = l + 1
    /\ UNCHANGED jr

MatchCapture ==
    /\ Row.kind = "capture"
    /\ Capture
    /\ snap'.leased = Set(Row.leased)
    /\ l' = l + 1
    /\ UNCHANGED jr

MatchDrop ==
    /\ Row.kind = "drop"
    /\ snap.leased = Set(Row.leased)
    /\ DropSnap
    /\ l' = l + 1
    /\ UNCHANGED jr

\* A live-head fork of main, journaled: the child shares main's head roots.
MatchFork ==
    /\ Row.kind = "fork"
    /\ WithFork /\ ~gen.fork.on /\ ~jr.on
    /\ Set(Row.head.packs) = ColdPacks(head.refs)
    /\ jr' = [on |-> TRUE, refs |-> head.refs]
    /\ l' = l + 1
    /\ UNCHANGED vars

MatchReopen ==
    /\ Row.kind = "reopen"
    /\ Crash
    /\ gen.listed = Set(Row.listed)
    /\ QueuePacks(gen) = Set(Row.queue)
    /\ files' = Set(Row.files)
    /\ HeadsAre(head.refs, gen.fork.on \/ jr.on, IF gen.fork.on THEN gen.fork.refs ELSE jr.refs)
    /\ l' = l + 1
    /\ UNCHANGED jr

MatchWrite ==
    /\ Row.kind = "write"
    /\ \E x \in Keys : Write(x)
    /\ l' = l + 1
    /\ UNCHANGED jr

TraceNext ==
    /\ l <= Len(TraceLog)
    /\ \/ MatchWrite \/ MatchCut \/ MatchRemove \/ MatchCapture \/ MatchDrop \/ MatchFork
       \/ MatchReopen

TraceSpec == TraceInit /\ [][TraceNext]_traceVars

\* Violated exactly when every row was matched: the trace conforms.
TraceUnfinished == l <= Len(TraceLog)

=============================================================================
