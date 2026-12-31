# Model

[API overview](../API.md).

`std.model` checks a pure reducer. It explores every state that a finite transition
relation can reach, checking `always` invariants and counting witnesses for `sometimes`
and `sometimes_step` coverage laws. It can check liveness under weak or strong fairness, follow
a recorded action list, or check whether an implementation's observations conform
to the same `Model`. The pure checks take no capabilities. The implementation
drivers can also exercise operations that wait.

A model represents faults and time as actions with budgets in its state. In the
[bag example](#example-a-bag-of-messages), delivery can take any message from the bag.
Drop and duplicate can be modeled as additional actions. `grounded` and every
`refines` or `invariant` alias are out of scope.

## The model

```hirsel
pub type Model[S: key, A] {
    init: List[S],
    start: A,
    actions: own fn(S, mut List[A]) nowait,
    step: own fn(S, A) -> S nowait,
    done: own fn(S) -> bool nowait,
    always: List[Always[S, A]],
    sometimes: List[Sometimes[S]],
    sometimes_step: List[SometimesStep[S, A]],
    show: own fn(A, mut String) nowait
}
pub type Always[S: key, A] { label: String, holds: own fn(S, A, S) -> bool nowait }
pub type Sometimes[S: key] { label: String, holds: own fn(S) -> bool nowait }
pub type SometimesStep[S: key, A] { label: String, holds: own fn(S, A, S) -> bool nowait }
pub type Bounds { depth: u64, states: u64, step_steps: u64, step_bytes: u64 }
```

- **`init`** lists the initial states in order. An empty list is refused.
- **`actions(s, out)`** appends every action enabled in `s` to the empty list `out`, in a
  stable order. This list is the complete transition relation: the checker invents no
  action, and an action the list omits is never explored. Action *i* of state *s* is the
  *i*th entry.
- **`step(s, a)`** returns the successor. It is called only with an action that
  `actions(s)` returned.
- **`done(s)`** is true when `s` may legitimately have no successors.
- **`always`** are two-state laws. Each initial state `s` is checked as the pseudo-edge
  `(s, start, s)`, so a law over `next` alone also covers initial states. A law that
  matches on the action sees `start` there.
- **`sometimes`** are reach laws. They are counted on real edges only, never on initial
  states: a state the model starts in is not one that behaviour reached.
- **`sometimes_step`** are transition coverage laws. They match `(prev, action, next)`
  on real edges, including edges into previously visited states. Use them to require a
  particular action or transition branch even when other edges reach the same successor.
  A model must declare at least one witness in `sometimes` or `sometimes_step`.
- **`show`** renders an action in reports.

`Bounds` has no defaults and no constructor function: a law writes all four fields.
`depth` and `states` are count bounds. `step_steps` and `step_bytes` bound each call into
model code. Every call to `actions`, `step`, `done`, a `holds` or `show` runs as
`bound bytes step_bytes { isolate { bound steps step_steps { … } } }`, as a `std.prop` case
does.

The checker assigns each structurally distinct state an ordinal at first discovery. One
index covers borrowed initial states and owned successors. Exploration and conformance
read states by ordinal in discovery order at constant cost per read. A model-only ("ghost") field
is an ordinary field and is part of the key.

## Exploring

```hirsel
pub type Limit: key = Depth | States
pub type Coverage: key = Counts | Examples
pub type Path: key { initial: u64, choices: List[u64] }
pub type Stats {
    states: u64, edges: u64, depth: u64,
    witnessed: List[(String, u64)], examples: List[Option[Path]]
}
pub type Outcome = Closed(Stats) | ToDepth(Stats, Limit, Path) | Failed(Failure)
pub opaque type Failure
pub type Kind: key = Violated(String) | Stuck | Unwitnessed(String) | Handler
pub fn explore[S: key, A](m: Model[S, A], b: Bounds, coverage: Coverage) -> Outcome
pub fn failure_examples(f: Failure) -> View[List[Option[Path]]] in f noalloc
pub fn witness_actions[S: key, A](m: Model[S, A], b: Bounds, goal: u64, path: Path) -> List[A]
pub fn check[S: key, A](m: Model[S, A], b: Bounds) -> Result[(), ()]
pub fn kind(f: Failure) -> Kind
pub fn depth(f: Failure) -> u64 noalloc
pub fn report(f: Failure, mut out: String)
pub fn token(f: Failure, mut out: String)
```

`explore` is breadth first. Initial states have depth 0. Its order is fixed, so a model
and its bounds always give the same outcome:

1. For each initial state in list order: evaluate every `always` on `(s, start, s)` in
   list order, then insert `s` if it is new. A repeated initial state is not inserted
   twice.
2. Expand the frontier in discovery order. For a state `p` at depth `d < b.depth`, call
   `actions(p)`.
   - **Empty list.** If `done(p)` is false, the outcome is `Failed` with kind `Stuck`
     and the path to `p`. Otherwise `p` is a legitimate terminal state.
   - **Each action** `a`, in list order: compute `n = step(p, a)`, which is one edge,
     counted in `edges`. Evaluate every `always` on `(p, a, n)`, every `sometimes`
     on `n`, then every `sometimes_step` on `(p, a, n)`. Each coverage law that
     holds adds 1 to its count. Only after that, test whether `n` is
     visited. A visited `n` is not inserted again, but its edge has already been
     checked. A new `n` is inserted at depth `d + 1`.
3. The first `always` that returns false ends the walk with `Failed`, kind
   `Violated(label)`, and the path to that edge.

**Results.**

- **`Closed(stats)`.** The frontier emptied, every state was expanded, and every
  coverage count is above 0. The `witnessed` list contains the `sometimes` counts
  followed by the `sometimes_step` counts, each in declaration order. If any count
  is 0, the outcome is `Failed` with kind `Unwitnessed(label)` for the first zero
  count. The whole finite space was explored, so that law holds on no explored edge.
- **`ToDepth(stats, Depth, path)`.** A state at depth `b.depth` was discovered and is left
  unexpanded. Expanding stops at `b.depth`, so this is reported even when that state has
  no successors. The path names the first unexpanded state. Its coverage counts may be 0, and `ToDepth` does not judge them.
- **`ToDepth(stats, States, path)`.** A new state would have been inserted as state number
  `b.states + 1`. The path names the first excluded root or ends with the first
  excluded successor's action. The edge and its coverage hits count even though
  the successor was never admitted. The source layer may be partially expanded.
  Initial invariants run before admission, even with zero state slots. In that case
  the first valid root exhausts the bound with zero states and zero edges.
- **`stats.depth`.** On closure this is the greatest discovered depth. At a depth
  limit it is `b.depth`. When inserting a successor would exceed the state limit
  it is the source depth. All shallower layers have been expanded. When admitting
  roots hits the state limit it is zero and even the root layer is incomplete.
- **`Failed` with kind `Handler`.** A call into model code raised a failure. That
  includes `OutOfTime` under `step_steps` and `Capacity` under `step_bytes`. The failure
  carries the path to the state being expanded, and its report names the handler and
  the cause. It is a build's resource outcome when the cause is `OutOfTime` or a bound
  refusal ([step bounds](../../../docs/spec/budgets.md#mem-30-step-bounds)).

The visited set and the predecessor links are charged to the caller's current limit, as
other collection growth is. A refused admission raises `Capacity` from `explore`. There
is no partial verdict, and `b.states` is the way to stay inside memory with an answer.

`check` returns `Ok(())` on `Closed`. On `Failed` it raises `fail` with the report line,
and on `ToDepth` it reports depth, limit, state count, edge count and the first
excluded or unexpanded path as initial and action indices. A law that accepts a
horizon matches on `explore` itself.

No outcome is a run stop or a new cause. A violated law, a stuck state, an unwitnessed
coverage law and a handler failure are values. `check` turns them into one `fail(text)`.
"Stuck" is not the runtime's `Deadlock` ([run stops](../../../docs/spec/failure.md#fail-15-run-stops)),
which stops real tasks: a stuck model state is a finding about the model.

## Shortest examples

Use `explore(m, b, Counts)` for counts alone. This is the mode used by `check`.
It leaves `examples` empty. Use `explore(m, b, Examples)` to also keep one path
per hit goal. Both modes keep checking until closure, a bound or a failure.

`stats.examples[i]` corresponds to `stats.witnessed[i]`, including when two labels
are equal. Positions start at zero with the state goals and continue with the
transition goals. On failure, `failure_examples(f)` gives the same slots for the
completed edges so far. A predicate failure excludes its unfinished edge.
A missing slot value (`None`) means no completed hit was seen. Only an exhausted
frontier establishes that a goal is unreachable.

A path starts at `m.init[path.initial]`. Each choice is the zero-based index in the
current state's list of enabled actions. The checker uses the first matching real
edge in breadth-first order. Ties follow root order, then action order. The last
choice is the action that hit the goal even on a self-loop or a revisit.

`witness_actions(m, b, i, path)` follows those exact offers from the indicated root,
checks the invariants and requires goal `i` on the **last** real edge. It returns
the concrete actions. An empty path, a path beyond the depth bound, a bad index,
a missed goal or a callback failure raises a diagnostic. Replay uses the per-call
limits and does not search for other roots or expand the destination.

The optional bookkeeping stores one source and offer per goal and walks discovery
parents once per returned path. The caller pays for this storage, the returned
choices (at most `b.depth` per goal), and any requested action replay. Either mode
returns a single frontier path on a bound. No formatter runs to collect these paths.

## Paths, tokens and replay

A failure's path is the BFS predecessor chain. `depth(f)` is the number of transitions
on it:

- for `Violated`, the depth of the edge's source plus 1, or 0 for an initial
  pseudo-edge;
- for `Stuck` and `Handler`, the depth of the state being expanded;
- for `Unwitnessed`, 0, because there is no path.

 Because the walk is breadth first, it has
the fewest transitions of any path to the failing edge or state. Its **tape** is the
initial state's index in `init`, followed by the index of each action within its state's
`actions` list.

Edge callback failures name the zero-based offered action and, for predicates,
the declaration label. The tape ends at the source. Replay rescans that state's
actions in order. Gathering actions, testing a terminal state and checking initial
invariants have no offered action.

If `show` fails, the rendered path stops at that action's source and a separate
rendering diagnostic names the cause, action index and source depth. The original
kind, cause, depth and full replay tape remain intact.

`token` writes that tape in `std.prop`'s
[token format](prop.md#report-and-replay) with case index 0:
`01, uleb128(0), uleb128(count), uleb128(each value)`, in standard base64 with padding.
The format is unchanged, but the token is decoded by `std.model.replay`, not by `std.prop`.

```hirsel
pub type Replayed = Reproduced(Failure) | NoLongerFails
pub fn replay[S: key, A](m: Model[S, A], b: Bounds, text: String) -> Replayed

pub type Trace[A] { initial: u64, steps: List[TraceStep[A]] }
pub type TraceStep[A] { choice: u64, action: A, label: Result[String, String] }
pub fn replay_trace[S: key, A](m: Model[S, A], b: Bounds, text: String) -> (Replayed, Trace[A])
pub fn witness_trace[S: key, A](m: Model[S, A], b: Bounds, goal: u64, path: Path) -> Trace[A]
```

`replay` follows the tape from its initial state regardless of `b.depth`. It evaluates
the edge predicates and each state's enabled list as `explore` does, returns the first
failure on the path, and judges the final state if it reaches the end. If an index is
not below its list's length, or the tape ends early, `replay` raises
`model: config: token does not fit this model at step I`.

The report is one line. The token comes first and is never cut:

```text
model: violated: reproduce: model.replay(m, b, "AQAEAAAAAA=="); always never_wrap at depth 3; path: init 0, Inc, Inc, Inc
```

The other kinds have the same layout: `model: stuck: …; at depth D; path: …`,
`model: unwitnessed: sometimes LABEL; closed with S states`, and
`model: handler: …; CAUSE in HANDLER at depth D; path: …`, where CAUSE is
`task.causes_text` of the raised failure. Rendered paths are cut at 1,024 bytes with `…`.

## Developer path traces

`replay_trace` follows the same token as `replay` and returns its replay verdict
alongside the chosen action sequence. `witness_trace` checks the same final-edge
coverage condition as `witness_actions` and returns that sequence. Each step keeps
the zero-based action choice, the concrete action, and the result of the model's
`show` callback. A failed display is reported in `label` as `Error` and does not
change the model verdict.

These traces are an opt-in developer representation. A caller can render them as
DOT or another format and must escape labels for that format. The trace is an
observed path. It does not claim that omitted actions or states are impossible.
Use the original `Outcome` to say whether exploration closed or stopped at a
depth/state cutoff. A replay token and `report` remain the canonical failure
reason and reproduction recipe.

## Following an action trace

```hirsel
pub type Followed = FollowedTrace(List[(String, u64)]) | FollowFailed(u64, FollowReason)
pub type FollowReason: key = Disabled | FollowViolated(String) | FollowHandler(String, String) | FollowLimit(Limit)
pub fn follow[S: key, A: key](m: Model[S, A], b: Bounds, actions: List[A]) -> Followed
```

Use `follow` when a recorded tape can be projected to the model's concrete actions.
It checks `always` on the initial pseudo-edges at step 0, then on each real edge.
It matches each supplied action by key against the enabled list at that step.
It accepts a valid prefix, including the empty trace.

With several distinct initial states, `follow` keeps their paths in `init` order.
An action eliminates paths on which it is disabled. `FollowFailed(step, Disabled)`
identifies the first action enabled on none of the remaining paths. A violated invariant
or a handler failure on any path being evaluated ends replay at that step. Action steps
are numbered from 1. `FollowViolated` carries the invariant label. `FollowHandler`
carries the handler name, the first matching offer index for edge callbacks, and the cause, including `OutOfTime` or `Capacity` for exhaustion
of the per-call step or byte budget.

`b.states` caps the number of distinct initial states. Exceeding it returns
`FollowFailed(0, FollowLimit(States))`. `b.depth` caps the number of actions followed.
An extra action returns `FollowFailed(step, FollowLimit(Depth))` before any handler
runs for that action.

`FollowedTrace` contains the positive witness counts for the first path in `init`
order that completed the trace. As in `explore`, `sometimes` counts precede
`sometimes_step` counts, each in declaration order. Each matching real edge adds
one hit, including repeated traversals of an edge. Compare the returned labels with
`explore`'s `Closed(stats).witnessed` to measure coverage of reachable labels.

## Liveness

```hirsel
pub type LeadsTo[S: key, A, C: key] {
    premise: own fn(S) -> bool nowait,
    goal: own fn(S) -> bool nowait,
    fair_class: own fn(A) -> Option[C] nowait
}
pub type LivenessTrace[A] { initial: u64, prefix: List[A], trigger: u64, cycle: List[A] }
pub type Liveness[A] = Satisfied | Inconclusive(Limit) | LivenessViolated(LivenessTrace[A]) | LivenessHandler(String, String)
pub fn leads_to[S: key, A, C: key](m: Model[S, A], b: Bounds, law: LeadsTo[S, A, C]) -> Liveness[A]
pub fn leads_to_with_strong[S: key, A, C: key](
    m: Model[S, A], b: Bounds, law: LeadsTo[S, A, C], strong_classes: List[C],
) -> Liveness[A]
```

`leads_to` checks `p ~> q`. Every time `premise` holds on a reachable state, `goal`
must hold at that state or at a later state on every weakly fair execution.
Return `Some(key)` from `fair_class` to put an action in a fairness class. A class
is enabled at a state if any enabled action belongs to it. Weak fairness requires
a class that remains enabled forever to run infinitely often. Classes may contain
multiple actions. Return `None` for actions without a fairness obligation,
including faults. Model finitely many faults with a budget in the state.

`leads_to_with_strong` requires each listed class to run infinitely often if
it is enabled infinitely often, even across gaps. Other classes stay weak.
An empty list gives the same result as `leads_to`. Fairness applies to the
whole class. Give two actions different keys if each needs its own turn.

Use strong fairness only where the scheduler promises service across repeated
opportunities. The [Fleet issuer law](../../programs/fleet_topology/oracle_laws.hirsel)
models the [issuer retry contract](../../../proofs/fleet/FleetProgress.tla).
Each attempt has three ticks. A deadline can interrupt delivery every time,
even if every work stage gets a turn. The law makes each stage and delivery
strong while demand, stabilization and the timer stay weak. A seeded loss of
the durability acknowledgement on the last tick still permits endless retries
that never offer delivery. This is a scheduling assumption in the model.

The checker finds strongly connected components with Tarjan's algorithm, starting
from each reachable state where the premise holds and the goal is false. Once a
path enters a goal state, that premise is discharged. On a violating cycle,
each weak class must run or be disabled at least once. Each strong class must
run or be disabled everywhere. If a strong class is enabled in a component
but all its edges leave it, the checker removes the enabling states and
searches the remaining components again. A smaller fair cycle may survive.
The prefix can still pass through the removed states. The checker may join
several paths within a component to witness all obligations on one cycle.

A finite execution can also violate the law if it reaches a state with no
enabled actions before the goal. This applies to both legitimate terminal states
and states that `explore` would report as `Stuck`.

- `Satisfied` means the reachable graph closed without a fair counterexample.
- `Inconclusive(limit)` means the depth or state bound prevented closure and the
  explored portion yielded no counterexample. An unexpanded state supplies
  neither outgoing edges nor evidence of disablement or deadlock. At the state
  cap, the checker still records all enabled classes and edges to known states.
- `LivenessViolated(trace)` is conclusive even if the graph did not close.
- `LivenessHandler(name, cause)` reports a failed or budget-exhausted callback.
  The bounds on each call apply to `premise`, `goal`, and `fair_class` as well as
  `actions` and `step`.

The trace identifies the zero-based index in `m.init`. Apply its `prefix` actions
from there. The premise holds after the first `trigger` actions, and the goal is
false from that point onward. For a lasso, apply `cycle` at the end of the prefix
to return to the exact same state. The cycle is non-empty and can repeat forever.
An empty `cycle` represents a deadlock or terminal state at the end of the prefix.
For key actions, check action enablement with `follow`. Select that initial state
and pass the prefix followed by one cycle, with room in the replay depth bound
for both lists.

Both liveness checks use the transition graph given by `init`, `actions`, and `step`.
Use `explore` to check `done`, `always`, and coverage witnesses. Each check
deduplicates states by their full keys. The liveness checks keep the graph's edges.

For eventually stable reconciliation, use `premise` to recognize when the desired
node and fault schedule have frozen, and `goal` to check that the incumbent is the
desired node. Declare the controller's progress actions fair. Use an `always`
law to check that a reconciled incumbent stays at the desired node while the world
remains stable.

## Bag

```hirsel
pub opaque type Bag[M: key + ordered]: key
pub fn bag_new[M: key + ordered]() -> Bag[M] noalloc
pub fn bag_add[M: key + ordered](mut b: Bag[M], take m: M)
pub fn bag_remove[M: key + ordered](mut b: Bag[M], m: M) -> bool
pub fn bag_count[M: key + ordered](b: Bag[M], m: M) -> u64
pub fn bag_size[M: key + ordered](b: Bag[M]) -> u64 noalloc
pub fn bag_entries[M: key + ordered](b: Bag[M]) -> View[List[(M, u64)]] in b noalloc
```

A `Bag` is an unordered multiset of messages for a model's network. It is stored as a list of
`(message, count)` pairs, sorted by message with every count at least 1. So two bags that
hold the same messages the same number of times are equal and hash alike, whatever
order they were filled in, and a `Bag` field keeps the state a `key`.

- `bag_add` adds one copy.
- `bag_remove` removes one copy and returns false when there is none.
- `bag_size` counts copies.
- `bag_entries` lists each distinct message once with its count, in message order.

A model enumerates deliveries from `bag_entries`, one action per distinct message, so equal
copies do not multiply the branching.

A bag never collapses copies. Two sends of one message followed by one delivery leave a count
of 1. A model that needs a FIFO link keeps a `List` instead. That restriction is part of
the model, and the bag does not imply it.

## Trace conformance

```hirsel
pub type Boundary[S: key, A, L: key, O: key] {
    label: own fn(A) -> L nowait,
    observe: own fn(S, A, S) -> Option[O] nowait,
    show: own fn(L, O, mut String) nowait
}
pub type Seen[L: key, O: key] { hint: L, seen: O }
pub type Reason[L: key] = NoTransition | HintMismatch(L)
pub type Conformance[L: key] = Conforms(u64, u64) | Diverged(u64, u64, Reason[L]) | Incomplete(u64, Limit)
pub fn conforms[S: key, A, L: key, O: key](m: Model[S, A], b: Bounds, v: Boundary[S, A, L, O], trace: List[Seen[L, O]]) -> Conformance[L]
pub fn conforms_check[S: key, A, L: key, O: key](m: Model[S, A], b: Bounds, v: Boundary[S, A, L, O], trace: List[Seen[L, O]]) -> Result[(), ()]
```

`conforms` asks whether a real shell's observed trace is one the model allows, at the
observable boundary only. It takes the same `Model` that `explore` checks, so the model
that conforms is the model that was checked. It does not read the shell's private state.

- A transition `(s, a, n)` is **observable** when `observe(s, a, n)` is `Some(o)`. It is
  **internal** when the result is `None`.
- The shell's trace is the list of what it emitted at its boundary, in order: durable
  writes, replies, sends. Each entry carries the action label the shell claims for it as
  a **hint**.

**The compatible set.** The walk keeps the set of model states the trace could have
reached. **Closing** a set adds every state reachable from it by internal transitions,
which is stuttering. The trace may also end at any point.

1. `C` starts as the closure of `init`.
2. For entry *i* with `(hint h, seen o)`, the next set is the closure of every
   `step(s, a)` with `s` in `C`, `a` in `actions(s)`, `observe(s, a, step(s, a)) == Some(o)`
   and `label(a) == h`. Both the observation and the label must match. A label alone
   never certifies a step, and the observation is checked first.
3. If that set is empty, entry *i* is the end of the **first impossible observable
   prefix**, and the result is `Diverged(i, width, reason)`.
   - `width` is the size of `C` before entry *i*.
   - `reason` is `HintMismatch(l)` when some transition from `C` produces observation
     `o` under another label. `l` is the first such label in exploration order, which
     tells the author that the shell mislabels the step.
   - Otherwise `reason` is `NoTransition`: the model cannot produce `o` from any state the
     prefix allows.
4. If every entry is consumed, the result is `Conforms(entries, widest)`, where `widest`
   is the largest `C` seen.

States are iterated in insertion order and actions in list order, so every result is
deterministic. `always` laws are not re-checked during conformance: `explore` checks the
model, and `conforms` checks the shell against the model. A law about a protocol counts as
grounded in real code only when both pass.

**Bounds.** The bounds are explicit and never hidden.

- `b.states` caps the size of `C`. A closure or step that would grow `C` past it stops
  the walk with `Incomplete(i, States)`.
- `b.depth` caps the internal steps in any one closure. A state that needs more stops the
  walk with `Incomplete(i, Depth)`.
- In `Incomplete(i, _)` and `Diverged(i, _, _)`, *i* counts the entries fully matched
  before the walk stopped. It is also the zero-based index of the entry being
  processed. A cap hit while closing `init` gives `Incomplete(0, _)`.

`Incomplete` is never reported as `Conforms` or `Diverged`, because a capped set may have
dropped the state that matched. Handler calls run under `step_steps` and `step_bytes` as
in `explore`. A handler failure raises its failure out of `conforms`, as the generator
failure does in `std.prop`.

`conforms_check` returns `Ok(())` on `Conforms`. Otherwise it raises one line:

```text
model: conforms: diverged at entry 2 of 3 (recv 3): no transition; 1 compatible state before it
model: conforms: diverged at entry 1 of 2 (send 1): observation fits only under hint recv
model: conforms: incomplete at entry 4: more than 64 compatible states
```

No reverse direction exists in this version. Driving model-chosen actions back into a
shell needs a per-program driver, and none exists yet.

## Driving an implementation

Use `drive_snapshot` for a reducer whose complete state can be saved and restored.
Use `drive_reset` for an implementation that can start again from each initial
state, such as a service with an isolated database. Both drivers take ownership
of the harness `c` and call `reset(mut c, initial)` before using it. They require
`Tasks` for the step and allocation limits around calls that can wait.

```hirsel
pub bound DriveValue = key + inert + send
pub type StepResult[O: DriveValue]: key + send = Applied(O) | Refused
pub type DriveSut[C: send, S: DriveValue, A, I: DriveValue, O: DriveValue] {
    tasks: Tasks,
    reset: fn(mut C, S),
    apply: fn(mut C, I) -> StepResult[O],
    project: fn(C) -> S nowait,
    inputs: fn(S, mut List[I]) nowait,
    input_of: fn(A) -> I nowait,
    observe: fn(S, A, S) -> Option[O] nowait
}
pub type DriveSnapshot[C: send, K: DriveValue] {
    save: fn(C) -> K nowait,
    restore: fn(mut C, K) nowait
}
pub type DriveBounds {
    model: Bounds,
    max_edges: u64,
    max_concrete_per_state: u64,
    max_concrete_total: u64,
    max_stutter: u64
}
```

Before breadth-first traversal the driver checks the model with `explore`, including its invariants and
coverage requirements. A model failure returns `InvalidModel(failure)`. Supply
the same `Model` as for trace checking. Separate what the caller can request
from what actually happened. For example, two actions may both map to
`Claim(2)` while their observations are `Won` and `Superseded`. The caller
sends only `Claim(2)`. Return the observed result from `apply` and derive the
full abstract state from the implementation in `project`.

At each projected state the driver builds an ordered list of distinct inputs.
It takes visible model actions in breadth-first order through silent steps,
then appends new probes from `inputs`. Keep both orders stable for replay.
A transition with `observe == None` is silent. The driver admits silent paths
before and after an observation, deduplicating equal states. An unexplored
silent successor beyond `max_stutter` makes the answer bounded. Set this
limit to zero for lockstep driving and give internal commands an explicit
acknowledgement if the implementation must execute them.

* An enabled input must return `Applied(o)`. A single compatible transition
  must account for both `o` and the projected state. A legal losing outcome
  is an observation. A refusal is `RefusedLegal`. An unrecognized output is
  `OutputMismatch`. A recognized output with the wrong state is `StateDrift`.
* A disabled probe must return `Refused` and leave the projection unchanged.
  Acceptance is `AcceptedIllegal` and a changed projection is `RefusalDrift`.
  Only declared probes are checked.
* A reset that projects to the wrong initial state is `ResetDrift`. A callback
  failure carries its name and cause in `DriveHandler`.

`drive_snapshot(m, d, snap, bounds, take c)` explores exact pairs of projected
state and saved key. The key must capture **all** concrete state that can affect
future behaviour. A changed key after refusal queues a new realization too.
The driver restores the parent from each distinct child and checks both the
saved key and the projection. A mismatch is `RestoreBroken`. A graph with no
distinct reachable realization cannot expose a no-op restore.

`drive_reset(m, d, bounds, take c)` resets and replays a shortest representative
history before each input. **Reset coverage cannot establish closure over
hidden concrete state.** Two histories reaching the same projection can
leave different private state. In either mode the driver checks the outcomes
the implementation actually produces. It need not produce every alternative
the model allows.

`Verified(stats)` means the selected traversal closed. `stats.states` counts
distinct projections and `stats.realizations` counts queued representatives.
`transitions` and `refusals` count successful checks, excluding prefix replays.
`witnessed` counts model coverage predicates on the first matching visible
transition for each successful application.

`stats.work` counts callback calls by purpose, each as `attempts` that started
and `successes` that returned within their bounds. A refused input counts as a
success. Repeating a recorded path is history, including everything reset or
applied by `drive_replay` or to confirm a broken restore.

| Field | Calls |
|---|---|
| `root_resets` | `reset` to an initial state during the search |
| `history_resets` | `reset` before repeating a path, or to repeat a reset |
| `history_applications` | `apply` for an input on a path being repeated |
| `fresh_applications` | `apply` for an input being tried at a state |
| `node_saves` | `save` after a reset or an application |
| `check_saves` | `save` after a restore, to compare its key |
| `restores` | `restore` |

`project` runs once after each successful reset, application and restore and is
not counted. `DriveFailed` and `ReplayPassed` carry no stats, so they report no
work.

```hirsel
pub type DrivePath: key {
    initial: u64,
    choices: List[u64],
    restored_from: Option[Path]
}
```

`Bounded(stats, limit, path)` leaves coverage open. `ModelLimit(Depth)` and
`ModelLimit(States)` retain the model bounds. Depth also limits input histories.
`Edges` limits the sum of applications and refusal probes. `ConcretePerState`
and `ConcreteTotal` limit snapshots including roots. `Stutter` limits silent
closure. `Resource(name, cause)` reports callback budget exhaustion. Model
exploration paths use action indices. A `DrivePath` uses input indices, and its
`restored_from` is `None` except as described below.
`drive_check(outcome)` accepts only `Verified` and fails with a diagnostic for
other outcomes.

For `DriveFailed(fault, path)`, `drive_token(path)` encodes the initial index
and input indices in the standard base64 tape format. Breadth-first traversal
finds a shortest failing input prefix. The driver repeats a failing sequence
from reset and compares each step result and projection. `Flaky(k)` identifies
the first difference, counting reset as zero and the first input as one.

A restore before an input can fail because of the state the implementation was
in, which may belong to another branch. `path` then names the state being
restored and `path.restored_from` names where the implementation was: the last
input it took, or the root it was last reset to. After `RestoreBroken` the driver
rebuilds both from reset and repeats that restore. If it does not fail again the
fault is `Flaky(k)`, with `k` one more than the number of inputs in `path`: the
failure depended on something the saved key does not capture. A restore that
raises is `DriveHandler` with the same `path`. It is not repeated, because the
failed call took the implementation.

`drive_replay(m, d, Some(snap), bounds, take c, token)` returns the reproduced
`DriveFailed` or `ReplayPassed` when the prefix succeeds. For reset replay,
pass a typed `None` of type `Option[DriveSnapshot[C, ()]]`. A token whose path
has `restored_from` carries a second count and tape for it after the first.
Replay then repeats that one restore, returns `ReplayPassed` if it succeeds, and
raises `model: config: token replays a restore and needs a snapshot` without a
snapshot. A token with one tape replays its inputs only. Replay checks only
the selected history and skips full model exploration. It can also report
a bound. The tape records choices only, so retain the original fault to
compare across implementations.

## Exploring with history

Use the [Monitor](#judging-a-trace-against-a-rule) from a trace rule to check
every reachable prefix in a test. For example, an answer must match the oldest
outstanding request on its queue.

```hirsel
pub type History[S: key, M: key + plain]: key { state: S, memory: M }
pub fn with_history[S: key, A, M: key + plain](
    take base: Model[S, A], take rule: Monitor[S, A, M],
) -> Model[History[S, M], A]
```

`let m = std.model.with_history(take base, take rule)` builds an ordinary
model. Construction calls `rule.start` on each root in order, under the
caller's budget. The initial pseudo-edge checks that memory without advancing
it. Each real edge runs the reducer once and passes the old memory, previous
state, action and successor to `rule.step` within the same step budget.
After the original invariants, a new invariant rejects `rule.bad(memory)`
with `Violated(rule.label)`. It gets the usual predicate budget.

Exploration merges paths exactly when both state and memory agree. Store only
facts needed for future decisions and forget discharged obligations. A ghost
field in the reducer would have the same effect on equality. This form keeps
the rule independent of the reducer and lets tests reuse the same actions,
terminal condition, laws, goal order and rendering. A test can add goals over
`memory` directly. Use `explore`, `witness_actions`, `follow` and `replay`
on the returned model. The state cap counts pairs, so a finite model can
still reach `ToDepth` before closure. A cutoff leaves the rule undecided.

The [Runner grant laws](../../programs/runner/grant_mint_model_laws.hirsel)
track arrival ranks independently for each mint task, starting with up to ten
unsent requests. The answer must match both use and serial number. In the
seeded shared queue, a call jumps ahead of an earlier bind. Either arrival
order now produces the same queue, but only one permits answering the call
first. The shortest failure is `arrive 1, arrive 0, mint 0, resolve 0`.
Restoring FIFO makes that replay succeed and both requests settle. The
per-use model also witnesses a later grant after a fault or refusal on the
same use, at the edge that grants it. All this memory belongs to the test.
Closure covers the modeled schedules and request domain only.

## Judging a trace against a rule

```hirsel
pub type Monitor[S: key, A, M: key + plain] {
    label: String,
    start: own fn(S) -> M nowait,
    step: own fn(M, S, A, S) -> M nowait,
    bad: own fn(M) -> bool nowait
}
pub type Cut: key = LastSeen | Settled
pub type Explained: key { path: Path, broke: Option[u64] }
pub type Judgement[L: key] =
    Holds(u64, u64)
    | Breaks(Explained)
    | Ambiguous(Explained, Explained)
    | Departs(u64, u64, Reason[L])
    | Unfinished(u64, Limit, Option[Explained])
pub fn judge[S: key, A, L: key, O: key, M: key + plain](m: Model[S, A], b: Bounds, v: Boundary[S, A, L, O], rule: Monitor[S, A, M], cut: Cut, trace: List[Seen[L, O]]) -> Judgement[L]
```

`conforms` asks whether some model path explains a trace. `judge` asks whether the
paths that explain it keep a rule, when the trace does not show every step the rule
depends on. The walk is the compatible-set walk of `conforms`, with the rule's memory
carried beside each state:

- `start` gives a root's memory. `step` folds every transition, internal or
  observable, into it. A path **breaks** the rule once `bad` holds for its memory, and
  stays broken.
- Two paths that reach the same state with the same memory and the same broken flag at
  one position merge. No path is dropped because it broke the rule.
- With `LastSeen` the judged interval ends at the last observation. With `Settled` it
  also takes the internal steps after it.

The result:

- `Holds(entries, widest)`: every explanation keeps the rule. `widest` is the largest
  compatible set, counting memory.
- `Breaks(e)`: every explanation breaks it, and `e` is one of them.
- `Ambiguous(keeps, breaks)`: the trace has explanations of both kinds. The observable
  boundary cannot decide the rule, and both paths are given.
- `Departs(i, width, reason)`: no model path explains the trace. The fields are those of
  `Diverged`.
- `Unfinished(i, limit, found)`: a bound cut the walk at entry `i`, which is a final
  verdict only when it is `Ambiguous`. `found` is an explanation reached before the cut,
  when there is one.

`Ambiguous` survives a cut because both its explanations are real paths. `Holds` and
`Breaks` are never reported from a capped walk, because a dropped state could have
been the other kind.

`Explained.path` is a tape in the format of [replay](#paths-tokens-and-replay): an
initial index, then each action's index in its state's `actions`, hidden and
observable steps alike. `broke` counts the entries matched when the path first broke
the rule. Results are deterministic: states, memory and actions are visited in order,
and the first safe and first broken final states are explained.

`b.states` caps the products at one position. `b.depth` caps the internal steps
between two observations. The monitor runs under `step_steps` and `step_bytes` as the
handlers do, and a monitor failure raises out of `judge`.

## Choosing a question

```hirsel
pub type Cost: key { actions: u64, altered: u64 }
pub type Scope: key = Exhaustive | Sampled
pub type Report: key { candidates: u64, distinct: u64, cases: u64, scope: Scope }
pub type Question: key { case: u64, largest: u64, groups: u64 }
pub type Selection: key = Ask(Question, Report) | Alike(Report) | NoCandidates | Malformed(u64) | Oversized
pub fn choose[O: key + plain](rows: List[List[O]], costs: List[Cost], scope: Scope) -> Selection
pub type Answer[O: key + plain]: key = Skip | NeedsContext | Permit(List[O])
pub type Narrowed: key = Unchanged | Undecidable | Remaining(List[u64]) | Revisit
pub fn narrow[O: key + plain](rows: List[List[O]], case: u64, answer: Answer[O]) -> Narrowed
```

Each row of `rows` is one candidate's outcome on every case. `choose` picks the case
whose worst answer rules out the most distinct candidates. `largest` is the number of
distinct candidates that answer still leaves, and `groups` is the number of distinct
outcomes on that case. Ties go to fewer actions, then fewer altered facts, then the
first case. Copies of a candidate do not change the choice.

- `Alike` means no case separates the candidates. It is an equivalence only under an
  `Exhaustive` scope.
- `Malformed(i)` names the first row whose length differs from `costs`.
- `Oversized` means more than `CANDIDATES_MAX` candidates or `CASES_MAX` cases.

`narrow` keeps the candidates whose outcome on `case` is permitted. A skip, or a case
outside a row, leaves them `Unchanged`, and `NeedsContext` gives `Undecidable`.
`Revisit` means no candidate is permitted, which questions the candidates or the
assumptions, not the answer.

```hirsel
pub type Row[V: key + plain, A: key + plain]: key { visible: V, allowed: List[A] }
pub type Enumeration: key = Complete | Partial
pub type Witness[V: key + plain, A: key + plain]: key { visible: V, group: List[u64], rows: List[u64], obligations: List[List[A]] }
pub type Feasibility[V: key + plain, A: key + plain]: key = Possible(List[(V, A)]) | Conflict(Witness[V, A]) | Unsettled(Option[Witness[V, A]]) | NoRows | Unknown(u64) | Invalid | TooMany
pub fn feasible[V: key + plain, A: key + plain](domain: List[A], rows: List[Row[V, A]], enumeration: Enumeration) -> Feasibility[V, A]
pub fn replays[V: key + plain, A: key + plain](domain: List[A], rows: List[Row[V, A]], w: Witness[V, A]) -> bool
```

`feasible` asks whether one decision, which sees only `visible`, can pick an action
from `domain` that every row with that view allows. `Possible` gives one action per
view. `Conflict` gives a view whose rows share no action, reduced by deletion to a
smallest conflicting subset. Only a `Complete` enumeration is definitive. A `Partial`
one gives `Unsettled`, with the conflict when it found one. With no rows, a complete
enumeration gives `NoRows`. `Unknown(i)` names a row that allows an action outside
`domain`. `Invalid` is an empty domain, a repeated action or more than `ACTIONS_MAX`
actions. `TooMany` is more than `ROWS_MAX` rows or a row allowing more than
`ACTIONS_MAX` actions. `replays` re-checks a witness against the rows, independently
of `feasible`.

## Example: a counter

```hirsel
type Act = Start | Inc
fn wrap_model() -> std.model.Model[u64, Act] {
    let mut init: List[u64] = list.new()
    list.push(mut init, 0)
    let mut sometimes: List[std.model.Sometimes[u64]] = list.new()
    list.push(mut sometimes, std.model.Sometimes(label: string.from("wrap"), holds: fn(s: u64) -> bool { s == 0 }))
    std.model.Model(
        init: take init, start: Start,
        actions: fn(s: u64, mut out: List[Act]) { list.push(mut out, Inc) },
        step: fn(s: u64, a: Act) -> u64 { (s + 1) % 3 },
        done: fn(s: u64) -> bool { false },
        always: list.new(), sometimes: take sometimes, sometimes_step: list.new(),
        show: fn(a: Act, mut out: String) { string.push(mut out, "Inc") })
}
```

With `Bounds(depth: 10, states: 10, step_steps: 1000, step_bytes: 4096)` and
`Counts` coverage, this model gives
`Closed(Stats(states: 3, edges: 3, depth: 2, witnessed: [("wrap", 1)], examples: []))`.

1. State 0 is initial, at depth 0.
2. Edge 0→1 inserts 1 at depth 1.
3. Edge 1→2 inserts 2 at depth 2.
4. Edge 2→0 is the third edge. `wrap` holds on its `next`, so the count is 1, and 0 is
   already visited.
5. The frontier is empty.

The `wrap` count depends on step 2's order: the edge is checked before the visited
test.

## Example: a bag of messages

The state is `(sent, delivered, net)`, with `net: Bag[u64]`, and starts at `(0, 0, {})`.
`actions` appends `Send` when `sent < 2`, then one `Deliver(m)` for each entry of
`bag_entries(net)`. `Send` adds message 7 and increments `sent`. `Deliver(m)` removes one
`m` and increments `delivered`. `sometimes both: delivered == 2`, and
`done: delivered == 2`.

By hand, the reachable states are written `(sent, delivered)`, and the bag always holds
`sent − delivered` copies of 7. In discovery order:

| depth | state | expanded edges, in action order |
|---|---|---|
| 0 | (0,0) | Send → (1,0) |
| 1 | (1,0) | Send → (2,0), Deliver(7) → (1,1) |
| 2 | (2,0) | Deliver(7) → (2,1) |
| 2 | (1,1) | Send → (2,1), already visited |
| 3 | (2,1) | Deliver(7) → (2,2); `both` +1 |
| 4 | (2,2) | no actions, `done` |

With `Counts` coverage, the outcome is
`Closed(Stats(states: 6, edges: 6, depth: 4, witnessed: [("both", 1)], examples: []))`.
A bag that kept a set would hold one 7 after two sends, never reach `(2,2)`, and report
`Unwitnessed("both")`.

With `done: false`, the same model reports `Failed` with kind `Stuck` at `(2,2)`, depth 4.
Its path is init 0, then action 0 four times (Send, Send, Deliver(7), Deliver(7)). The
tape is `[0, 0, 0, 0, 0]`, so the token is `AQAFAAAAAAA=`.

## Example: conformance

The pipe model has state `(sent, outbox, wire, got)` and starts at `(0, 0, 0, 0)`.

| action | enabled when | effect | observed as |
|---|---|---|---|
| `Send` | `sent < 2` | `sent + 1`, `outbox + 1` | `(Send, sent + 1)` |
| `Ship` | `outbox > 0` | `outbox − 1`, `wire + 1` | internal |
| `Recv` | `wire > 0` | `wire − 1`, `got + 1` | `(Recv, got + 1)` |

The label is the action's name, and the observation `O` is the number seen.

**The trace `[(Send,1), (Send,2), (Recv,1), (Recv,2)]` conforms.** By hand:

| entry | compatible set after closing |
|---|---|
| start | {(0,0,0,0)} |
| (Send,1) | {(1,1,0,0), (1,0,1,0)} |
| (Send,2) | {(2,2,0,0), (2,1,1,0), (2,0,2,0)} |
| (Recv,1) | {(2,1,0,1), (2,0,1,1)} |
| (Recv,2) | {(2,0,0,2)} |

The result is `Conforms(4, 3)`. Without the stuttering closure, the set after
`(Send,1)` would be {(1,1,0,0)} and the set after `(Send,2)` would be {(2,2,0,0)}. Its
wire is empty, so `(Recv,1)` would diverge.

**The trace `[(Send,1), (Recv,1), (Recv,3)]` diverges.**

- After `(Recv,1)` the set is {(1,0,0,1)}.
- The only enabled action in `(1,0,0,1)` is `Send`, which emits 2, so no action under
  any label emits 3 and the reason is `NoTransition`.
- The result is `Diverged(2, 1, NoTransition)`, and the first impossible observable
  prefix is all three entries.

**The trace `[(Send,1), (Send,1)]` diverges on its hint.**

- From {(1,1,0,0), (1,0,1,0)}, a `Send` would be observed as 2.
- `Recv` from `(1,0,1,0)` is observed as 1.
- The result is `Diverged(1, 2, HintMismatch(Recv))`.

## Checker self-test corpus

The generated oracle in `core/std/tests/model_graphs.hirsel` covers all 81 ordered
two-vertex graphs with two optional outgoing actions per vertex. It derives counts
and shortest paths from the four slots and checks both bounds for all 45 graphs
that reach the second vertex.

The hand-derived corpus lives in `std.model`'s contract tests (`core/std/tests/model.hirsel`). Each entry has an outcome derived by
hand. Each bad entry names the checker bug that would make it report the wrong outcome.
The scaling case closes a 1,024-state ring under a linear step bound. There is no
expected-failure registry. A negative entry asserts its exact `Failed` kind, depth and
token in its own body.

| Case | Model | Expected | Checker bug it catches |
|---|---|---|---|
| Counter closure | counter mod 3 (above) | `Closed`, 3 states, 3 edges, depth 2, wrap 1 | a missing edge or state count; `sometimes` evaluated after pruning (wrap 0) |
| Ring closure under a step bound | counter mod 1,024, one increment per state | closed at depth 1,023 with one wrap within 192 steps per state | scanning all earlier states on each expansion |
| Unwitnessed transition | counter mod 3 with `Inc` enabled and `Reset` omitted, both mapping 2 to 0 | `Unwitnessed("wrap by reset")`, depth 0, empty tape | counting only the destination (`Closed`), or skipping coverage on edges into visited states (`Unwitnessed("wrap by increment")`) |
| Edge into visited state | counter mod 3 plus `always never_wrap: !(p == 2 && n == 0)` | `Violated("never_wrap")`, depth 3, token `AQAEAAAAAA==` | `always` skipped on an edge into a visited state (reports `Closed`) |
| Depth horizon | counter mod 3 with `Bounds.depth = 1` | `ToDepth`, `Depth`, states 2, edges 1, depth 1 | a horizon reported as `Closed` |
| State horizon | counter mod 3 with `Bounds.states = 2` | `ToDepth`, `States`, states 2, edges 2, depth 1 | a state bound that hides the checked edge, or that reports `Closed` |
| Bag multiset | bag model (above) | `Closed`, 6 states, 6 edges, depth 4, both 1 | a bag that collapses copies (`Unwitnessed("both")`) |
| Stuck state | bag model, `done` false | `Stuck`, depth 4, token `AQAFAAAAAAA=` | a successor-free state folded into `Closed`; a `done` state reported stuck |
| Distinct initial states | two initial states `(0, false)` and `(0, true)`, no actions, `done` true, `sometimes any: true` | `depth 0`: `ToDepth`, `Depth`, states 2, edges 0; `depth 1`: `Unwitnessed("any")` | dedup by hash or by a projection that merges the two states (states 1); `sometimes` counted on initial states (`Closed`) |
| Initial violation | `init [5]`, `always small: n < 4` | `Violated("small")` at depth 0, token `AQABAA==` | initial states not checked |
| Handler timeout | counter mod 3 with `step_steps = 0` | `Handler` at depth 0, `OutOfTime` in `actions` | a handler failure reported as a law verdict, or one escaping as a run stop |

Notes:

- **Distinct initial states** runs twice. With `Bounds.depth = 0` the outcome is `ToDepth(Stats(states: 2,
  edges: 0, depth: 0, ..), Depth, ..)`. Both states are discovered at depth 0 and left
  unexpanded. With `depth = 1` it is `Unwitnessed("any")`, because `sometimes` counts
  real edges only and the model has none.
- **Initial violation.** The pseudo-edge `(5, start, 5)` fails, so the path is init 0 alone. The tape
  is `[0]`, and the token is base64 of `01 00 01 00`.

Trace conformance adds four entries:

| Case | Trace | Expected | Bug it catches |
|---|---|---|---|
| Conforming pipe trace | the conforming pipe trace | `Conforms(4, 3)` | no stuttering closure (diverges at entry 2) |
| Impossible transition | the impossible `(Recv,3)` | `Diverged(2, 1, NoTransition)` | a final-state-only check, or a label taken as proof |
| Mislabeled hint | the mislabeled `(Send,1)` | `Diverged(1, 2, HintMismatch(Recv))` | hints ignored, or hints trusted over observations |
| State cap | the conforming trace with `Bounds.states = 2` | `Incomplete(1, States)`: closing after `(Send,2)` reaches a third state | a cap reported as `Conforms` or `Diverged` |
