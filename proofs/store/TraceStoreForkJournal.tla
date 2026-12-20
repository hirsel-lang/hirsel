------------------------ MODULE TraceStoreForkJournal ------------------------
(*
 * Trace validation of the Store crash sim against StoreForkJournal. The trace is
 * the NDJSON test_store_fork_retention_trace prints (core/programs/store/
 * store_retention_trace_laws.hirsel); proofs/gate/check/store.hirsel writes the cfg. Children
 * are the rows' heads after main (slot 0, listed first), as (name, branch id).
 *
 * Each row must be one model action whose result equals what the sim observed:
 *   fork     Return of that child: the fork call returned success, so its
 *            Prepare, Send, Sync, Durable and Install ran unobserved before it;
 *   cut      Checkpoint or Delete, publishing exactly the row's children;
 *   reopen   Reopen, recovering exactly the row's children (the Crash before it
 *            is unobserved, and may keep any journal suffix past the last sync);
 *   write, capture, drop and remove rows touch no fork state.
 * A fork row leaves the MANIFEST alone: a synced fork is in the journal, and only
 * the next cut row can publish it.
 *
 * The trace conforms iff TLC reports TraceUnfinished violated. The fork call's
 * own steps and the crash match no row, so TLC's depth is not a row number: a
 * negative control names the row it must stop at (RefuseRow) and checks that
 * TLC reaches it (ReachedRefuseRow violated) and never passes it
 * (StoppedAtRefuseRow holds).
 *)
EXTENDS StoreForkJournal, Json, IOUtils

TraceFile ==
    IF "TRACE_FILE" \in DOMAIN IOEnv THEN IOEnv.TRACE_FILE ELSE "traces/fork-trace-green.ndjson"

TraceLog == ndJsonDeserialize(TraceFile)

CONSTANT RefuseRow   \* a negative control's refused row; 0 otherwise

VARIABLE l

traceVars == <<vars, l>>

Row == TraceLog[l]

Kids(hs) == {Child(hs[i].name, hs[i].id) : i \in 2..Len(hs)}

TraceInit ==
    /\ Init
    /\ l = 1

\* The steps of a fork call before its return, and a crash.
Unobserved ==
    /\ \/ \E n \in Names : Prepare(n)
       \/ Send \/ Sync \/ Durable \/ Install
       \/ \E k \in 0..Len(journal) : Crash(k)
    /\ UNCHANGED l

MatchFork ==
    /\ Row.kind = "fork"
    /\ call.name = Row.head.name /\ call.id = Row.head.id
    /\ Return
    /\ l' = l + 1

MatchCut ==
    /\ Row.kind = "cut"
    /\ Checkpoint \/ \E n \in Names : Delete(n)
    /\ manifest'.heads = Kids(Row.heads)
    /\ l' = l + 1

MatchReopen ==
    /\ Row.kind = "reopen"
    /\ Reopen
    /\ heads' = Kids(Row.heads)
    /\ l' = l + 1

MatchOther ==
    /\ Row.kind \in {"write", "capture", "drop", "remove"}
    /\ UNCHANGED vars
    /\ l' = l + 1

TraceNext ==
    /\ l <= Len(TraceLog)
    /\ Unobserved \/ MatchFork \/ MatchCut \/ MatchReopen \/ MatchOther

TraceSpec == TraceInit /\ [][TraceNext]_traceVars

\* Violated exactly when every row was matched: the trace conforms.
TraceUnfinished == l <= Len(TraceLog)

\* Violated when rows 1..RefuseRow-1 have all matched.
ReachedRefuseRow == l # RefuseRow

\* Violated when row RefuseRow matched too.
StoppedAtRefuseRow == l <= RefuseRow

=============================================================================
