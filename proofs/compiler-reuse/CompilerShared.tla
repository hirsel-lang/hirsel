--------------------------- MODULE CompilerShared ---------------------------
(* The test programs of one run, built in order, when several go on from one check. README.md maps
   each action to the compiler.

   Each program has one test. It may read a word of the result of F, which every test can call, and
   it may make the one instance that serves a stream. The first program that is not known to pass is
   checked with the tests of all later ones. The rounds over the bodies read `terms`, and nothing
   else that one program is given and another is not. What a program may use, what it reaches and
   its code are its own. *)
EXTENDS Integers, FiniteSets, Sequences, TLC

CONSTANTS Fault, Count, MaxFeatures

Programs == 1..Count

Every == [
    reads: {{}, {1}, {2}},                  \* the words of F it reads, none if it does not call F
    serves: BOOLEAN,
    grant: {"unneeded", "given", "lacking"},
    breaks: {{}, {1}, {1, 2}},              \* the terms under which its body is refused
    terms: 1..2]

Features(t) ==
    Cardinality({f \in {"reads", "serves", "grant", "breaks", "terms"} :
        CASE f = "reads" -> t.reads = {}
          [] f = "serves" -> t.serves
          [] f = "grant" -> t.grant /= "unneeded"
          [] f = "breaks" -> t.breaks /= {}
          [] f = "terms" -> t.terms = 2})

Tests == {t \in Every : Features(t) <= MaxFeatures}

VARIABLES
    test,       \* the test of each program
    disk,       \* the contents of the sources now
    taken,      \* the contents every program of the run is built from
    held,       \* what a joint check left
    answers,    \* the programs built so far
    over

vars == <<test, disk, taken, held, answers, over>>

NoHeld == [tests |-> {}, module |-> {}, first |-> 0, terms |-> 0, from |-> 0]
Refused == [accepted |-> FALSE]

At == Len(answers) + 1
Later == {i \in Programs : i > At}

----------------------------------------------------------------------------
(* What a program gives when it is built by itself. *)

Allowed(i) == test[i].grant /= "lacking"
Passes(i, terms) == terms \notin test[i].breaks
PassesAlone(i) == Passes(i, test[i].terms) /\ Allowed(i)

Image(from, terms, serves, words) ==
    [accepted |-> TRUE, from |-> from, terms |-> terms, serves |-> serves, words |-> words]

Alone(i, from) ==
    IF PassesAlone(i) THEN Image(from, test[i].terms, test[i].serves, test[i].reads) ELSE Refused

----------------------------------------------------------------------------
Init ==
    /\ test \in [Programs -> Tests]
    /\ disk = 0
    /\ taken = 0
    /\ held = NoHeld
    /\ answers = <<>>
    /\ over = FALSE

Edit ==
    /\ disk = 0
    /\ disk' = 1
    /\ UNCHANGED <<test, taken, held, answers, over>>

Source == IF Fault = "Reread" THEN disk ELSE taken

(* Judge and finish the program from what the check of `h` left. *)
Finish(h) ==
    LET judged == IF Fault = "Grants" THEN h.first ELSE At
        words == CASE test[At].reads = {} -> {}
                   [] Fault = "Callers" -> UNION {test[i].reads : i \in h.tests}
                   [] Fault = "First" -> test[h.first].reads
                   [] OTHER -> test[At].reads
        serves == IF Fault = "Beside" THEN \E i \in h.tests : test[i].serves ELSE test[At].serves
    IN IF Allowed(judged) THEN Image(h.from, h.terms, serves, words) ELSE Refused

(* A refused program ends the run. *)
Answer(how, answer) ==
    /\ answers' = Append(answers, answer @@ [how |-> how])
    /\ over' = (Len(answers') = Count \/ (~answer.accepted /\ Fault /= "Continue"))
    /\ UNCHANGED <<test, disk, taken>>

(* The program of a held state needs its module back, and so do the programs to come. *)
Leave(h, module, answer) ==
    IF h.tests /= {} /\ h.module = {} /\ answer.accepted /\ Later /= {}
    THEN [h EXCEPT !.module = module]
    ELSE h

GoesOn == held.module /= {} /\ (held.terms = test[At].terms \/ Fault = "Terms")

GoOn ==
    /\ ~over
    /\ GoesOn
    /\ LET answer == Finish(held) IN
        /\ held' = Leave([held EXCEPT !.module = {}], held.module, answer)
        /\ Answer("shared", answer)

(* Check the tests of this program and of all later ones. If that is refused, the program checks
   its own. *)
Together ==
    /\ ~over
    /\ ~GoesOn
    /\ Later /= {}
    /\ LET tests == Later \cup {At}
           state == [tests |-> tests, module |-> {}, first |-> At, terms |-> test[At].terms,
                     from |-> Source]
           passes == Allowed(At) /\ \A i \in tests : Passes(i, test[At].terms)
           own == IF Fault = "Blamed" THEN Refused ELSE Alone(At, Source)
       IN IF passes
          THEN /\ held' = Leave(state, tests, Finish(state))
               /\ Answer("first", Finish(state))
          ELSE /\ held' = IF Fault = "Kept" THEN Leave(state, tests, own) ELSE NoHeld
               /\ Answer("fallback", own)

(* The last program has nobody to share with. Any other may be known to pass from an earlier run,
   and then checks no more than its own tests. *)
Apart ==
    /\ ~over
    /\ ~GoesOn
    /\ LET answer == Alone(At, Source) IN
        /\ held' = Leave(held, {At}, answer)
        /\ Answer("apart", answer)

Next == Edit \/ GoOn \/ Together \/ Apart
Spec == Init /\ [][Next]_vars

----------------------------------------------------------------------------
Built == {i \in DOMAIN answers : answers[i].accepted}

(* A program is accepted, and refused, exactly as it is by itself. *)
AcceptedAlone == \A i \in Built : PassesAlone(i)
RefusedAlone == \A i \in DOMAIN answers \ Built : ~PassesAlone(i)

(* Its image does not depend on the programs it was checked with. *)
ImageIsItsOwn ==
    \A i \in Built :
        /\ answers[i].terms = test[i].terms
        /\ answers[i].serves = test[i].serves
        /\ answers[i].words = test[i].reads

ReadersGetTheirWords == \A i \in Built : test[i].reads \subseteq answers[i].words

(* Every program of a run is built from the sources the run captured. *)
OneCapture == \A i \in Built : answers[i].from = taken

(* A program that goes on finds the module the held state is about, with its own test in it. *)
HeldFits == held.module /= {} => held.module = held.tests /\ (~over => At \in held.tests)

----------------------------------------------------------------------------
How(i) == IF i \in Built THEN answers[i].how ELSE "none"

NeverShared == ~(How(1) = "first" /\ \A i \in 2..Count : How(i) = "shared")
NeverSkipped == ~(How(1) = "first" /\ How(2) = "apart" /\ How(3) = "shared")
NeverReplaced == ~(How(1) = "first" /\ How(2) = "first" /\ How(3) = "shared")
NeverRescued == ~(How(1) = "fallback" /\ Built = Programs)
NeverSpared == ~(How(1) = "first" /\ Len(answers) = 2 /\ ~answers[2].accepted)
NeverEdited == ~(disk /= taken /\ \E i \in Built : answers[i].how = "shared")
============================================================================
