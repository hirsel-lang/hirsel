------------------------- MODULE TraceCompilerPlan -------------------------
(* Plans the compiler made (`proof_trace_plan` in compiler/hirsel-compiler), as runs of
   CompilerPlan. A row is one build: its program, how many bodies the plan observed and how many
   saved observations it took, and the words it left out of each result. *)
EXTENDS CompilerPlan, Json, IOUtils

(* What the compiler sees of a callee's constants. The model gives a caller the constant it reads out
   of a callee's result. The compiler keeps such a result in a stack slot and does not follow the
   word through it, so it leaves out fewer words. It still plans again when that callee settles. *)
SlotConstants(p, i, known) ==
    CASE i = "F" /\ p.w1 = "zero" -> 1 :> 0
      [] i = "G" /\ p.x = "zero" -> 2 :> 0
      [] OTHER -> None

VARIABLES matched, observed, replayed

TraceLog == ndJsonDeserialize(IOEnv.TRACE_FILE)
Row == TraceLog[matched + 1]
traceVars == <<vars, matched, observed, replayed>>

Reads(call) == [calls |-> call.calls, reads |-> {call.reads[k] : k \in DOMAIN call.reads}]
ProgramOf(row) ==
    [row.program EXCEPT !.main = Reads(row.program.main), !.aside = Reads(row.program.aside)]
LeavesOut(known, pairs) ==
    /\ DOMAIN known = {pairs[k][1] : k \in DOMAIN pairs}
    /\ \A k \in DOMAIN pairs : known[pairs[k][1]] = pairs[k][2]

TraceInit ==
    /\ Init
    /\ prog = ProgramOf(TraceLog[1])
    /\ matched = 0 /\ observed = 0 /\ replayed = 0

TraceNext ==
    /\ matched < Len(TraceLog)
    /\ \/ /\ Edit /\ prog' = ProgramOf(Row)
          /\ UNCHANGED <<matched, observed, replayed>>
       \/ /\ Start
          /\ observed' = 0 /\ replayed' = 0
          /\ UNCHANGED matched
       \/ /\ Observe /\ observed < Row.observed
          /\ observed' = observed + 1
          /\ UNCHANGED <<matched, replayed>>
       \/ /\ Replay /\ replayed < Row.replayed
          /\ replayed' = replayed + 1
          /\ UNCHANGED <<matched, observed>>
       \/ /\ Lower
          /\ observed = Row.observed /\ replayed = Row.replayed
          /\ \A i \in Funs : LeavesOut(plan'.known[i], Row.known[i])
          /\ matched' = matched + 1
          /\ UNCHANGED <<observed, replayed>>

TraceSpec == TraceInit /\ [][TraceNext]_traceVars

\* Violated exactly when every row was matched: the trace conforms.
TraceUnfinished == matched < Len(TraceLog)
=============================================================================
