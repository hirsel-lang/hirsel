--------------------------- MODULE CompilerOutput --------------------------
(* From lowered functions to a placed image, its evidence and a claim about them. README.md maps
   each action to the compiler.

   P and Q are lowered functions; Q calls P. P's second version is longer, so it moves Q and
   changes the call in it, though Q is the same fragment. Two builders share a fragment cache, a
   retained earlier image and one output path. A saved fragment may be filed under another body's
   key. Its origin, written where it was generated, still says what it was made from. *)
EXTENDS Integers, FiniteSets, TLC

CONSTANTS Fault, Builders, MaxBuilds, MaxEdits, MaxCrashes, MaxMistakes

NONE == "none"
Funs == {"P", "Q"}
Cores == [P: {1, 2}, Q: {1, 2}]

VARIABLES
    core,       \* the lowered bodies the current program needs
    cache,      \* saved fragments: the key each is filed under, its code and its origin
    kept,       \* the retained earlier image, which nobody rewrites
    out,        \* the image at the output path
    note,       \* the evidence beside it
    proc,       \* each builder's process
    claims,     \* the bundles somebody has proved something about
    accepted,   \* the claims a consumer accepted, with the image it held
    whole,      \* every image some build finished
    told,       \* how the last build to say so finished
    budget

vars == <<core, cache, kept, out, note, proc, claims, accepted, whole, told, budget>>

(* Code stands for the bytes generated from a body. *)
Made(f, c) == [key |-> <<f, c>>, code |-> <<f, c>>, origin |-> <<f, c>>]
Size(code) == IF code = <<"P", 2>> THEN 2 ELSE 1

(* A placed function: its code, where it starts, and where its call to P goes. *)
Place(p, q) == [P |-> [code |-> p, at |-> 0, to |-> 0],
                Q |-> [code |-> q, at |-> Size(p), to |-> 0 - Size(p)]]

Fresh(c) == Place(<<"P", c.P>>, <<"Q", c.Q>>)

Blank == [P |-> [code |-> <<"P", 0>>, at |-> 0, to |-> 0],
          Q |-> [code |-> <<"Q", 0>>, at |-> 0, to |-> 0]]
NoNote == [image |-> Blank, body |-> [P |-> 0, Q |-> 0], reused |-> 0]

Idle == [pc |-> "idle", core |-> [P |-> 1, Q |-> 1], frag |-> [f \in {} |-> 0], reused |-> 0,
         base |-> Blank, image |-> Blank, todo |-> {}, alone |-> FALSE]

Init ==
    /\ core = [P |-> 1, Q |-> 1]
    /\ cache = {}
    /\ kept = Blank
    /\ out = Blank
    /\ note = NoNote
    /\ proc = [b \in Builders |-> Idle]
    /\ claims = {}
    /\ accepted = {}
    /\ whole = {}
    /\ told = "none"
    /\ budget = [builds |-> MaxBuilds, edits |-> MaxEdits, crashes |-> MaxCrashes,
                 mistakes |-> MaxMistakes]

Edit ==
    /\ budget.edits > 0
    /\ \E c \in Cores \ {core} : core' = c
    /\ budget' = [budget EXCEPT !.edits = @ - 1]
    /\ UNCHANGED <<cache, kept, out, note, proc, claims, accepted, whole, told>>

(* The code of one body is filed under another's key. *)
Misfile ==
    /\ budget.mistakes > 0
    /\ \E e \in cache : \E c \in {1, 2} :
        /\ <<e.key[1], c>> /= e.key
        /\ cache' = {o \in cache : o.key /= <<e.key[1], c>>}
                    \cup {[e EXCEPT !.key = <<e.key[1], c>>]}
    /\ budget' = [budget EXCEPT !.mistakes = @ - 1]
    /\ UNCHANGED <<core, kept, out, note, proc, claims, accepted, whole, told>>

(* Anything may rewrite the file at the output path. *)
Scribble ==
    /\ budget.mistakes > 0
    /\ out /= Blank
    /\ out' = [out EXCEPT !.P.code = <<"P", 0>>]
    /\ budget' = [budget EXCEPT !.mistakes = @ - 1]
    /\ proc' = [b \in Builders |-> [proc[b] EXCEPT !.alone = FALSE]]
    /\ UNCHANGED <<core, cache, kept, note, claims, accepted, whole, told>>

Paired(image, n, c) == n.body = c /\ n.image = image /\ image = Fresh(c)

(* A build with nothing to do still looks at the pair: two builds that raced can leave the image
   of one beside the evidence of the other. *)
Current == IF Fault = "Unpaired" THEN out = Fresh(core) ELSE note.body = core /\ note.image = out

Start(b) ==
    /\ proc[b].pc = "idle"
    /\ budget.builds > 0
    /\ budget' = [budget EXCEPT !.builds = @ - 1]
    /\ IF Current
       THEN /\ told' = IF Paired(out, note, core) THEN "kept" ELSE "unpaired"
            /\ UNCHANGED proc
       ELSE /\ proc' = [o \in Builders |->
                IF o = b
                THEN [Idle EXCEPT !.pc = "emit", !.core = core,
                                  !.base = IF Fault = "OutputBase" THEN out ELSE kept,
                                  !.alone = \A c \in Builders : proc[c].pc = "idle"]
                ELSE [proc[o] EXCEPT !.alone = FALSE]]
            /\ UNCHANGED told
    /\ UNCHANGED <<core, cache, kept, out, note, claims, accepted, whole>>

Needed(b) == Funs \ DOMAIN proc[b].frag

(* A saved fragment fits when its origin names the body this build lowered. *)
Take(b) ==
    /\ proc[b].pc = "emit"
    /\ \E f \in Needed(b) : \E e \in cache :
        /\ e.key = <<f, proc[b].core[f]>>
        /\ e.origin = e.key \/ Fault = "Origin"
        /\ proc' = [proc EXCEPT ![b].frag = (f :> e.code) @@ @, ![b].reused = @ + 1]
    /\ UNCHANGED <<core, cache, kept, out, note, claims, accepted, whole, told, budget>>

Emit(b) ==
    /\ proc[b].pc = "emit"
    /\ \E f \in Needed(b) :
        LET made == Made(f, proc[b].core[f])
        IN /\ proc' = [proc EXCEPT ![b].frag = (f :> made.code) @@ @]
           /\ cache' = {o \in cache : o.key /= made.key} \cup {made}
    /\ UNCHANGED <<core, kept, out, note, claims, accepted, whole, told, budget>>

(* Lay the fragments out again, then carry each old interval whose bytes are the ones needed. An
   output path is no base: what it holds need not be what a build put there. *)
Link(b) ==
    LET p == proc[b]
        want == Place(p.frag["P"], p.frag["Q"])
        base == p.base
        carried(f) ==
            CASE Fault = "Fixup" -> base[f].code = want[f].code
              [] Fault = "OutputBase" -> \E w \in whole : w[f] = want[f] /\ base /= Blank
              [] OTHER -> base[f] = want[f]
    IN /\ p.pc = "emit"
       /\ Needed(b) = {}
       /\ proc' = [proc EXCEPT ![b].pc = "write", ![b].todo = Funs,
                               ![b].image = [f \in Funs |-> IF carried(f) THEN base[f] ELSE want[f]]]
       /\ UNCHANGED <<core, cache, kept, out, note, claims, accepted, whole, told, budget>>

(* One rename puts the whole image in place. *)
Publish(b) ==
    /\ proc[b].pc = "write"
    /\ IF Fault = "InPlace"
       THEN \E f \in proc[b].todo :
                /\ out' = [out EXCEPT ![f] = proc[b].image[f]]
                /\ proc' = [proc EXCEPT ![b].todo = @ \ {f},
                                        ![b].pc = IF @ = "write" /\ proc[b].todo = {f}
                                                  THEN "note" ELSE @]
       ELSE /\ out' = proc[b].image
            /\ proc' = [proc EXCEPT ![b].pc = "note"]
    /\ kept' = IF proc'[b].pc = "note" THEN proc[b].image ELSE kept
    /\ whole' = whole \cup {proc[b].image}
    /\ UNCHANGED <<core, cache, note, claims, accepted, told, budget>>

(* The evidence names its image, the bodies, and how much of the build was reused. *)
Bundle(b) == [image |-> proc[b].image, body |-> proc[b].core, reused |-> proc[b].reused]

Record(b) ==
    /\ proc[b].pc = "note"
    /\ note' = Bundle(b)
    /\ claims' = claims \cup {Bundle(b)}
    /\ proc' = [proc EXCEPT ![b] = Idle]
    /\ told' = IF proc[b].alone /\ ~Paired(out, Bundle(b), proc[b].core) THEN "unpaired" ELSE told
    /\ UNCHANGED <<core, cache, kept, out, accepted, whole, budget>>

(* A killed build leaves whatever it had published, and fails. *)
Crash(b) ==
    /\ budget.crashes > 0
    /\ proc[b].pc /= "idle"
    /\ told' = IF Fault = "Report" /\ out /= Blank /\ out /= Fresh(proc[b].core)
               THEN "unfinished" ELSE told
    /\ proc' = [proc EXCEPT ![b] = Idle]
    /\ budget' = [budget EXCEPT !.crashes = @ - 1]
    /\ UNCHANGED <<core, cache, kept, out, note, claims, accepted, whole>>

(* A consumer holds a claim about one bundle, the evidence beside the output, and the output. *)
Accept ==
    \E c \in claims :
        /\ note = c \/ (Fault = "ImageOnly" /\ note /= NoNote /\ note.image = c.image)
        /\ note.image = out \/ Fault = "NoImage"
        /\ accepted' = accepted \cup {[claim |-> c, note |-> note, image |-> out]}
        /\ UNCHANGED <<core, cache, kept, out, note, proc, claims, whole, told, budget>>

Step(b) == Take(b) \/ Emit(b) \/ Link(b) \/ Publish(b) \/ Record(b)
Next ==
    \/ Edit \/ Misfile \/ Scribble \/ Accept
    \/ \E b \in Builders : Start(b) \/ Step(b) \/ Crash(b)

Spec == Init /\ [][Next]_vars
Progress == Spec /\ \A b \in Builders : WF_vars(Step(b))

----------------------------------------------------------------------------
(* The image a build is about to publish is the one a build with no cache makes. *)
ImageIsFresh ==
    \A b \in Builders : proc[b].pc \in {"write", "note"} => proc[b].image = Fresh(proc[b].core)

(* The output is one whole image, whoever is killed, unless something else rewrote it. *)
OutputIsWhole == budget.mistakes = MaxMistakes => out \in whole \cup {Blank}

(* A build that did not finish never presents what was there before as its own. *)
NoFalseFinish == told /= "unfinished"

(* A build that had nothing to do, or that ran with no other beside it, leaves an image and the
   evidence for it. *)
PairIsLeft == told /= "unpaired"

(* The accepted image is the one the claim is about, down to its whole bundle. *)
ClaimIsAboutImage == \A a \in accepted : a.image = a.claim.image
ClaimIsExact == \A a \in accepted : a.note = a.claim

Ends == \A b \in Builders : proc[b].pc = "emit" ~> proc[b].pc = "idle"

Alike == Permutations(Builders)

----------------------------------------------------------------------------
NeverCarried ==
    ~\E b \in Builders : /\ proc[b].pc = "write"
                         /\ proc[b].base.P = proc[b].image.P
                         /\ proc[b].base.Q /= proc[b].image.Q
NeverMoved ==
    ~\E b \in Builders : /\ proc[b].pc = "write" /\ proc[b].reused = 1
                         /\ proc[b].base.Q.code = proc[b].image.Q.code
                         /\ proc[b].base.Q.at /= proc[b].image.Q.at
NeverRefused ==
    ~\E b \in Builders : \E f \in Funs : /\ proc[b].pc = "emit" /\ f \in Needed(b)
                                         /\ \E e \in cache : /\ e.key = <<f, proc[b].core[f]>>
                                                             /\ e.origin /= e.key
NeverTorn ==
    ~(/\ \A b \in Builders : proc[b].pc = "idle"
      /\ note /= NoNote /\ note.image /= out)
NeverTwins ==
    ~\E c \in claims : note /= NoNote /\ note /= c /\ note.image = c.image /\ note.image = out
NeverKept == told /= "kept"
NeverAccepted == accepted = {}
============================================================================
