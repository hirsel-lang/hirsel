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

(* The plan also visits Aside, whose result is one register. It may leave out only a constant that
   every return gives, and Aside has none. No planned function calls Aside, so its visit changes
   nothing for F and G. It comes once, after their first visits and before a woken function. *)
VARIABLES
    matched, observed, replayed,
    asideRows,    \* what the last visit of Aside read
    asideVisited  \* whether this build has visited it

TraceLog == ndJsonDeserialize(IOEnv.TRACE_FILE)
Row == TraceLog[matched + 1]
asideVars == <<asideRows, asideVisited>>
traceVars == <<vars, matched, observed, replayed, asideVars>>

Reads(call) == [calls |-> call.calls, reads |-> {call.reads[k] : k \in DOMAIN call.reads}]
ProgramOf(row) ==
    [row.program EXCEPT !.main = Reads(row.program.main), !.aside = Reads(row.program.aside)]
LeavesOut(known, pairs) ==
    /\ DOMAIN known = {pairs[k][1] : k \in DOMAIN pairs}
    /\ \A k \in DOMAIN pairs : known[pairs[k][1]] = pairs[k][2]

AsideReads == <<[body |-> prog.aside,
                 visible |-> IF prog.aside.calls THEN "F" :> plan.known["F"] ELSE None]>>
AsideTurn ==
    /\ pc = "plan" /\ ~asideVisited
    /\ \A i \in Funs : seen[i] /= <<>>
InTurn == seen[Head(plan.queue)] = <<>> \/ asideVisited

TraceInit ==
    /\ Init
    /\ prog = ProgramOf(TraceLog[1])
    /\ matched = 0 /\ observed = 0 /\ replayed = 0
    /\ asideRows = <<>> /\ asideVisited = FALSE

TraceNext ==
    /\ matched < Len(TraceLog)
    /\ \/ /\ Edit /\ prog' = ProgramOf(Row)
          /\ UNCHANGED <<matched, observed, replayed, asideVars>>
       \/ /\ Start
          /\ observed' = 0 /\ replayed' = 0
          /\ asideVisited' = FALSE
          /\ UNCHANGED <<matched, asideRows>>
       \/ /\ Observe /\ InTurn /\ observed < Row.observed
          /\ observed' = observed + 1
          /\ UNCHANGED <<matched, replayed, asideVars>>
       \/ /\ Replay /\ InTurn /\ replayed < Row.replayed
          /\ replayed' = replayed + 1
          /\ UNCHANGED <<matched, observed, asideVars>>
       \/ /\ AsideTurn /\ observed < Row.observed
          /\ observed' = observed + 1
          /\ asideRows' = AsideReads /\ asideVisited' = TRUE
          /\ UNCHANGED <<vars, matched, replayed>>
       \/ /\ AsideTurn /\ replayed < Row.replayed
          /\ asideRows = AsideReads
          /\ replayed' = replayed + 1
          /\ asideVisited' = TRUE
          /\ UNCHANGED <<vars, matched, observed, asideRows>>
       \/ /\ Lower /\ asideVisited
          /\ observed = Row.observed /\ replayed = Row.replayed
          /\ \A i \in Funs : LeavesOut(plan'.known[i], Row.known[i])
          /\ LeavesOut(None, Row.known.Aside)
          /\ matched' = matched + 1
          /\ UNCHANGED <<observed, replayed, asideVars>>

TraceSpec == TraceInit /\ [][TraceNext]_traceVars

\* Violated exactly when every row was matched: the trace conforms.
TraceUnfinished == matched < Len(TraceLog)
=============================================================================
