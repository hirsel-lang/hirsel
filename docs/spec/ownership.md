# Ownership

## Checker state

A **slot** is a local binding, a parameter or a statement temporary. A **place** is a slot
followed by zero or more field, index, variant-payload and `Box`-payload steps
(`m.items[i]`). Checking a definition reads its body and the declarations it names
([LANG-8](language.md#lang-8-signatures)) in one pass in source order, and keeps exactly
this state; every rule of this specification that refuses a body is decided from it:

- the **slot table**: each slot's type, mode, writability, availability
  ([OWN-5](#own-5-availability)) and whether it is flagged ([OWN-18](#own-18-drop-flags));
- the **scope stack**: the open lexical scopes, each with its slots in declaration order,
  and the open regions, limits and labels;
- the **freeze records**: for each live view, its anchor places and extent
  ([OWN-10](#own-10-freezes)), and for each reservation its place and end
  ([OWN-11](#own-11-call-arguments), [OWN-12](#own-12-assignment));
- the **anchor sets**: for each scoped value, the places and regions it reads
  ([OWN-19](#own-19-scoped-values));
- the **outlives relation**: the reflexive transitive relation over the region parameters
  of the signature, closed once from its `where` clauses, and extended by the lexical scope
  tree and parameter-outlives-local edges as regions open
  ([MEM-6](memory.md#mem-6-roots)); root and placement checks read it and the declared type
  roots;
- the **typing context**: the signature, the expected type at each point
  ([LANG-11](language.md#lang-11-typing-is-local)), and at each open call the type and
  region arguments found so far and its unsuffixed literal arguments, pending until all
  the call's arguments are seen;
- the **accumulators**: for the definition and each open closure body, whether it can make a
  waiting call ([LANG-8](language.md#lang-8-signatures)), and for each open closure its
  captures in first-naming order ([LANG-14](language.md#lang-14-captures));
- distinct ownership slots for distinct binders, even when they have the same spelling. A new
  binding ends no loan and schedules no cleanup of the hidden owner. `let x = take x` takes
  the old owner; `let x: T` introduces an uninitialized slot. Assignment still writes the
  resolved slot. Normal and propagating exits clean all remaining owners in reverse order;
- the **capture descriptors**: for each scoped callable value, the slots or formal
  anchors it captures, each with its read and write paths and lexical scope, and the loans
  each activation holds ([OWN-21](#own-21-scoped-callbacks));
- the **construction frames**: for each open `emit` literal, its type and next field, and
  whether the current expression is a `?` operand or in tail position
  ([MEM-4](memory.md#mem-4-sized-destinations));
- the published **type summaries** ([OWN-2](#own-2-type-summaries)) and **manifest constant
  values** ([LANG-20](language.md#lang-20-constants)), which declaration preprocessing computes
  once ([index](index.md)) and checking reads and never recomputes. A computed constant's
  value is not checker state: it is evaluated after checking.

At a join ([OWN-16](#own-16-joins)), availability joins by its table, freeze records,
reservations, anchor sets and capture descriptors join by union, `mut` dominating view, and the accumulators by
"or" and concatenation. How an implementation represents this state, and how it emits drop
flags, is its choice; neither changes what is accepted.

### OWN-1: Representation is declared once

A nominal type's declaration fixes the representation of every value of that type, and
every use inherits it. `type T` is **own**, or plain (OWN-2); `@compact(W) type T` is
**region** data ([MEM-2](memory.md#mem-2-region-data)); `resource type T` is a **resource** (affine,
with a finalizer, [FAIL-11](failure.md#fail-11-resources)); `scoped type T` is scoped
([OWN-22](#own-22-scoped-types)). A use never writes a representation; it writes only a
mode (`view`, `mut`, `take`, `copy`). A type needed in two
representations is two types, such as `String` and `Text`.

```hirsel
type Inbox { items: List[String] }            // own
@compact(u32) type Name { text: Text }        // region
fn first(inbox: Inbox) -> u64 { list.len(inbox.items) }
```
```hirsel
fn bad(x: own Inbox) {}                        // refused: LANG-5, no representation at a use
```

### OWN-2: Type summaries

Each type declaration publishes one **summary**. This is its whole content:

- its kind (OWN-3) and declared bounds (OWN-4), with the type parameters that condition
  each;
- its region parameters and anchors ([MEM-6](memory.md#mem-6-roots), OWN-22);
- its logical size ([MEM-24](budgets.md#mem-24-logical-charges)), its layout obligations
  ([MEM-9](memory.md#mem-9-compact-types)), whether it is `packed` and `streamable`
  ([MEM-12](memory.md#mem-12-region-sequences));
- its **holds** set: which of communication resource (`Sender`, `Receiver`, `Latest`),
  other resource, capability, scoped value, region reference,
  **opaque owner** (a builder, `Causes` or an owning closure: an owner with no copy
  contract) and **raw handle** (`foreign.Ptr[K]`,
  [FFI-6](foreign.md#ffi-6-handles)) it contains at any depth.

Kind, size and layout read only the fields held inline. The indirections `Box`, `List`,
`Map`, `Rc`, `Arc`, `Task`, `Sender`, `Receiver`, callables and region references have a
fixed size and layout that does not read their payload's; inside a compact type, a
`SeqSpan` or `IndexedSpan` ends the layout the same way, by its header. These parts are computed in
dependency order and never iterated. A declaration whose computation re-enters a type
still being computed contains itself inline and is refused; the refusal is reported at the
field, continuing the cycle, of the cycle member whose definition identity (package, module
path, byte offset) is least. A logical size beyond `2^64 − 1` is refused too, at the field
or type argument that exceeds it; a smaller size that an engine cannot lay out is a resource
refusal ([PROG-6](programs.md#prog-6-one-meaning)). The holds set reads every field, through indirections too:
types that name each other through fields, at any depth, form a group, and every member of
a group holds the union of what the group's fields hold directly and what the other types
they name hold. Where a rule needs a type to hold nothing, a type parameter counts as
holding every category its bounds do not exclude: `plain` excludes resource, scoped value,
region reference and opaque owner, but not capability or raw handle, so `Wrap[T: plain] { item: T }` may hold a
capability; `inert` (OWN-4) excludes every category, and so does `codec`, which implies it. A generic declaration's summary is stated
in terms of its parameters and instantiated from the arguments' summaries at each use. A
parameter that no field **mentions** contributes nothing to it: a field mentions `T` when its
type is `T`, or names a type whose summary lets that argument position condition something,
at any depth. So a phantom parameter holds nothing and conditions no bound. A
`type` whose fields are all plain is **plain**: it is copied by `let`, by passing and by
capture, and has no cleanup. Scalars, `bool`, `char`, unit, plain callables, and tuples,
`Option` and `Result` of plain types are plain. The summaries of built-in types are in
[core](core.md#built-in-types). The checker reads summaries and never recomputes them.

```hirsel
type Point { x: i64, y: i64 }
fn twice(p: Point) -> (Point, Point) { let q = p; (p, q) }    // both copies are live
type Tree { label: String, kids: List[Tree] }                 // through List: no cycle
```
```hirsel
type A { b: B }                                           // refused: OWN-2, at A's field b
type B { a: A }
```

### OWN-3: Kinds

Every type has exactly one kind. A value is **copyable** when `let` copies it.

| kind | members | `let` | cleanup |
|---|---|---|---|
| plain | OWN-2 | copies | none |
| own | `type` with a non-plain field; `Box`, `List`, `String`, `Map`, the builders, `own fn` | moves | fields in reverse declaration order, then its blocks |
| region | `@compact type` ([MEM-2](memory.md#mem-2-region-data)); `Text`, `FixedSpan`, `SeqSpan`, `IndexedSpan`, `SeqIndex` | copies | freed with its region |
| resource | `resource type`; `Sender`, `Receiver`, `Task`; capabilities that hold state | moves | finalizer, then fields |
| counted | `Rc[T]`, `Arc[T]` | moves | release ([MEM-16](memory.md#mem-16-counting)) |
| scoped | `View[T]`, `Region`, `Dest`, `Writer`, `scoped fn`, `scoped type` | copies when every component is copyable, otherwise moves | cleans each owned component |

A tuple, `Option` or `Result` is scoped when a component is; otherwise it is plain when every
component is, and own otherwise. Any of them copies exactly when every component is
copyable, and its cleanup cleans each component. `View[T]` and `Region` are copyable;
`Dest`, `Writer` and `scoped fn` are not, and have no cleanup. A generic `T` is none of these until
instantiated; [OWN-23](#own-23-generic-bodies) says how a body treats it.

```hirsel
fn pair(a: String, b: String) -> u64 { let p = (view a, view b); let q = p; string.byte_len(q.0) }
```
```hirsel
scoped type Cursor { input: View[Bytes], owned: String }
fn f(c: Bytes, take s: String) { let x = Cursor(input: view c, owned: take s); let y = x; let z = x }
                                                          // refused: OWN-5, x moved
```

### OWN-4: Bounds

A bound declaration such as `pub bound Wire = codec + send` names a list of built-in bounds. A use in a declaration’s bound list expands to those bounds, with the same restrictions as writing each bound there. The ordinary visibility and module lookup rules apply.

The bounds are:

- `plain`: exactly the types of plain kind (OWN-2, OWN-3). An own type, `List[T]` and
  `Box[T]` included, never has it, whatever its arguments.
- `shareable`: plain types, counted types, and own types that declare it and whose fields
  are shareable; never resources, scoped or region types, owning closures, or types that hold
  a raw handle. Required of
  `Rc` and `Arc` payloads.
- `send`: [CONC-2](tasks.md#conc-2-the-send-bound).
- `key`: equality and hashing ([SEM-7](semantics.md#sem-7-equality-and-order)).
- `ordered`: total order (SEM-7).
- `codec`: the type has a codec ([SEM-10](semantics.md#sem-10-codecs)). Exactly the
  built-in types whose row lists it ([core](core.md#built-in-types)) and the nominal types
  that declare it have it. So a resource, scoped, region or counted type, a callable, a
  capability and every type that holds one of these never has it: no row lists them, a
  declaration with such a field is refused at that field, and a `resource`, `scoped` or
  `@compact` definition that declares `codec` is refused at the bound. A plain nominal type
  has it only when it declares it. Declaring it lets every module encode the type's fields
  and build its values from decoded bytes, so for an opaque type decoding is a
  construction outside its module that its owner has allowed. With `via`
  ([SEM-10](semantics.md#sem-10-codecs)), the type after it must have `codec` and every
  decode passes the owner's `from`. `codec` implies `inert`, on the type's own fields,
  `via` or not: each actual field must hold nothing (OWN-2), including after substituting
  type arguments, and a `via` type whose field holds anything is refused at that field. So
  decoding never builds authority, and a body may rely on `inert` for `T: codec`.
- `readable` and `buildable` independently admit structural borrowing and
  construction ([LANG-12](language.md#lang-12-generics)). Each implies `inert`.
  `codec` implies both, on a type declaration and on a type parameter: a codec
  already reads and builds its type in every module. Such a type never needs to
  write them, and a body may use structural operations on `T: codec`.
  Inference requires public transparent data with the same grant for every
  field, variant payload and collection element. A private or `pkg` type remains
  refused unless its owner declares the requested grant or `codec`. Declared
  grants use the same inertness and field checks as inference. For example,
  `type Hit: readable { id: u64 }` permits reading alone. A map requires
  the grant on both key and value, and building it also requires `key` on
  the key type. A description supplies neither grant.
  Resources, capabilities and `Secret` are excluded. For a transparent type
  with `via`, structural access follows its published representation and
  construction applies its validator. An opaque type that declares `codec`
  without `via` admits structural access to its fields, as its codec does. Written
  field access, construction and patterns outside its module stay refused. Without
  `codec`, an opaque type must declare each
  grant explicitly and publish a representation with
  `via R(to: expose, from: admit)`, whose hooks must be non-generic so that
  the owner publishes a closed representation. The ordinary projection and validation signatures of
  [SEM-10](semantics.md#sem-10-codecs) apply. The representation must itself
  admit the requested operation. The projection lends the representation and
  construction always calls the owner's validator. Structural grants can use
  these hooks without declaring a codec.
- `inert`: exactly the types whose holds set (OWN-2) is empty: no resource, capability,
  scoped value, region reference, opaque owner or raw handle at any depth. It is computed from the
  summary, like `plain`, and independent of it: `List[u64]` is inert and not plain, and a
  `Dir` is plain and not inert. On a type parameter it is a bound the argument must have,
  and a body may rely on it: a value of type `T: inert` carries no authority, so an owning
  closure may capture it ([LANG-14](language.md#lang-14-captures)).
- `noalloc_drop`: exactly the types whose cleanup reaches no finalizer other than `noalloc`
  ones ([LANG-8](language.md#lang-8-signatures)). It is computed, never granted by a declaration;
  every `plain` type has it, and a generic type has it when the arguments its cleanup reaches
  do. On a type parameter it is a bound the argument must have: a `noalloc` function that may
  drop a `T`, or a value that holds one, writes `[T: noalloc_drop]`. A parameter bounded
  `plain`, `shareable`, `inert` or `codec` has it too.
- `integer` admits the eight signed and unsigned integer types. `float` admits `f16`, `f32` and
  `f64`. Both bounds apply to function and type parameters in any package. A transparent
  alias of an admitted scalar satisfies its bound. A nominal declaration cannot promise
  either bound. Both imply `plain`, `shareable`, `send`, `cross`, `codec`, `inert`,
  `packed` and `streamable`. Integers also imply `key` and `ordered`. Float comparisons
  use the predicates in [SEM-2](semantics.md#sem-2-floats).
  [SEM-11](semantics.md#sem-11-vectors) gives a vector\'s bounds independently of the
  bounds of its lane type.
- `byte_array`: exactly the types `Inline[u8, N]`, computed, never granted by a declaration.
  It implies `plain` and says nothing of the length: a body reads and writes bytes of a
  `T: byte_array` with `a[i]` and `a[i] = x`, words with `inline.word_le`, `inline.word_be`,
  `inline.set_word_le` and `inline.set_word_be`, and vectors of `u8` with `inline.lanes` and
  `inline.set_lanes`, each under its ordinary bounds check, and `bytes[T]` is the length
  ([MEM-33](budgets.md#mem-33-reading-a-logical-charge)).
- `packed`, `streamable`: compact encodings
  ([MEM-12](memory.md#mem-12-region-sequences)), computed like `plain`; `streamable` implies
  `packed`, as MEM-12 defines it.

Every call is held to the bounds that the callee's declaration writes, whatever form the call
takes and whether or not the callee is a core operation without a Hirsel body. The refusal
names the type and the bound.

Plain types are `shareable` and `send` without declaring it. Otherwise a nominal type
declares the bounds it promises after its name (`type Node: shareable + send { .. }`), and
the declaration is checked once against its fields; a field naming a type, the declared
type included, reads that type's declared bounds and does not re-derive them, so there is
no fixpoint. A generic type's declared bounds are conditional, as a built-in's are: the
declaration is checked as if each type parameter had those bounds as well, and an
instance has a declared bound exactly when each type argument that the fields mention
(OWN-2) has it. So `type Pair[T]: shareable { a: T, b: T }` makes `Pair[u64]` shareable and
`Pair[HostFile]` not, while `type Id[T]: key { slot: u64 }` makes every `Id[X]` key. The
same rule gives the built-in rows of [core](core.md#built-in-types) their "when T", and an
opaque type's published summary carries which parameters condition each bound, without
its fields. A refusal is reported at the field whose type breaks the bound. A type without a declaration of `shareable`, `send`, `key`, `ordered` or `codec` does
not have it, plain types' `shareable` and `send` excepted.

`plain`, `inert`, `noalloc_drop`, `byte_array`, `packed` and `streamable` are never granted by a declaration.
Written after a type's name, each asserts an independently computed property, including on
an alias's expanded right-hand side. It must hold for every instantiation allowed by the
parameters' written requirements, not just those satisfying a conditional nominal promise.
A false assertion is refused at the written bound; a true one changes no published bound,
dictionary or layout.

```hirsel
type Leaf: shareable + send { n: List[u64] }
type Pair[T]: shareable { a: T, b: T }
type Holder { r: Rc[Pair[u64]] }
```
```hirsel
type Entry { name: String }
type Id[T]: key { slot: u64, generation: u64 }
fn same(a: Id[Entry], b: Id[Entry]) -> bool { a == b }      // T is phantom: Id[Entry] is key
```
```hirsel
type Entry { name: String }
type Item[T]: key { item: T }
fn same(a: Item[Entry], b: Item[Entry]) -> bool { a == b }  // refused: LANG-21, Entry is not key
```
```hirsel
type Tree: shareable { kids: List[Rc[Tree]], log: HostFile }  // refused: OWN-4, at log
```
```hirsel
type Pair[T]: codec { a: T, b: T }        // Pair[u64] is codec, Pair[HostFile] is not
type Id[T]: codec { slot: u64 }           // every Id[X] is codec
type Tree: codec { kids: List[Tree] }
```
```hirsel
type Handle: codec { name: String, file: HostFile }   // refused: OWN-4, at file
```
```hirsel
resource type Lease: codec { n: u64 }                 // refused: OWN-4, a resource is never codec
```
```hirsel
fn pick[T: integer](a: T) -> T { a }                      // any package may bound a parameter
type Money: integer { n: i64 }                            // refused: OWN-4, a declaration cannot promise integer
```
```hirsel
fn equals[T: inert + key](take x: T) -> own fn(T) -> bool { fn(y: T) -> bool { y == x } }
fn same[T: codec + key](take x: T) -> own fn(T) -> bool { fn(y: T) -> bool { y == x } }
```
```hirsel
type Tagged: inert { n: u64 }                             // a true assertion: Tagged's summary is inert
type Authority: inert { dir: Dir }                        // refused: OWN-4, at inert: Authority may hold a capability
```
```hirsel
type DoorWire: codec { n: u64 }
pub opaque type Door: codec via DoorWire (to: wire, from: open) { w: DoorWire, dir: Dir }   // refused: OWN-4, at dir: codec implies inert
fn wire(d: Door) -> View[DoorWire] in d { view d.w }
fn open(take w: DoorWire) -> Result[Door, ()] { Error(()) }
```

### OWN-5: Availability

Each owning slot is in one of four states at each point of a body: **uninit**, **live**,
**moved** or **maybe**. `let x: T` without an initializer is uninit; an initialization or
assignment makes it live; a move makes it moved; [OWN-16](#own-16-joins) makes maybe.
Reading, viewing, lending `mut`, moving and destructuring need live, and so does assigning
a part of a slot (a field, component or element); only a whole slot is assigned while it is
not live. A slot is
**writable** when it is declared `let mut` or is a `mut` or `take` parameter; assigning,
replacing or lending `mut` any place requires its slot to be writable. The one exception is
the first value of an immutable `let x: T` ([OWN-12](#own-12-assignment)), assigned while `x`
is uninit on every path. It releases nothing. A slot whose type borrows
([OWN-19](#own-19-scoped-values)) takes its anchors from its first value, so it is refused
here without an initializer.

```hirsel
fn f(take s: String) -> String { let t = s; t }
```
```hirsel
fn f(take s: String) -> String { let t = s; s }        // refused: OWN-5, s moved at 1:39
```
```hirsel
fn f(b: bool) -> String { let s: String; if b { s = "a" } else { s = "b" }; s }
```
```hirsel
fn f(b: bool) -> String { let s: String; if b { s = "a" }; s }    // refused: OWN-16, s may not have a value
```
```hirsel
type P { a: u64, b: String }
fn f(take p: P) { let q = p; p.a = 1 }                    // refused: OWN-5, at p.a: p moved
```

### OWN-6: let, take and copy

`let y = x` moves `x` when its type moves (OWN-3), and copies it otherwise. A block, `if` or
`match` that ends in `x` does the same wherever its value goes: `let (n, s) = { x }` and
`match ({ x }) { .. }` both move `x`. `take p` moves
the place `p`, which must be a whole slot, at an argument, field or `replace` position.
`take` is required where a place of a moving type is moved. It is allowed on a whole owned
variable of a copyable type, wherever a value is consumed: it ends the variable's use until
the whole variable is assigned again, while the bare variable is copied and stays live. A
fresh value (a call, a construction, a literal, a constant) is passed bare. `take` of an expression that
is not a place is refused. `copy x` copies a value whose type is plain or has the `plain` bound.
Whether `e?` consumes `e`, reads it in place or copies its payload is
[LANG-18](language.md#lang-18-errors).
Moving a place that is not a whole slot is [OWN-14](#own-14-no-partial-moves).
A resource or an opaque owner has no copy (OWN-2), so a use that would need a second one is
refused at that use: move the value with `take`, or keep a `View` of it.

```hirsel
fn keep(take xs: List[u64]) -> List[u64] { let ys = xs; ys }
fn dup[T: plain](x: T) -> (T, T) { (copy x, copy x) }
```
```hirsel
fn keep(take n: u64) -> u64 { n }
fn f(n: u64) -> u64 { let x = n + 1; keep(take x) + x }  // refused: OWN-5, x was moved
```
```hirsel
fn dup[T](x: T) -> (T, T) { (copy x, copy x) }          // refused: OWN-6, T is not plain
```

### OWN-7: Parameter modes

A parameter is a view for the call when unmarked, lent for the call when marked `mut`,
and owned by the callee when marked `take`. An argument for a `mut` parameter is written
`mut p`; an argument for a `take` parameter is written `take p` when it is a place of a
moving type. A whole owned variable of a copyable type may be written either way
([OWN-6](#own-6-let-take-and-copy)), and any other argument for it is bare. Write `bytes e` for a `bytes` parameter and `steps e` for
a `steps` parameter ([MEM-30](budgets.md#mem-30-step-bounds)). Every other argument is bare.
A constructor's payloads are `take` parameters. A missing or extra `mut`, `take`, `bytes`
or `steps` mark is refused at the argument. `view p` and `copy p` are expressions, not marks; like
any argument they are checked against the parameter's type
([LANG-11](language.md#lang-11-typing-is-local)). A bare place argument for
an unmarked parameter is a view; a copyable value is copied. An unmarked parameter of type
`T` also takes a `View[T]`, which passes as that same view: a view of a view is the view
itself, so `list.len(string.as_bytes(s))` passes the `View[Bytes]` unchanged. `mut p` is written nowhere
but as such an argument, and a view parameter of a moving type is never moved; either is
refused here, at the `mut p` or at the move.

A borrowed record parameter can refine its access. In
`mut r: Reader {data, mut cursor}` the body may read `data` and may read or
write `cursor`. It may access no other part through `r`. The caller still writes
`next(mut r, width)`. The type must resolve to a record, possibly an instance
such as `Table[K, V]`. A bare type parameter, sum, scalar or container is refused.
Only an unmarked or `mut` parameter may have a refinement. A shared parameter
permits only reads. A `mut` refinement must include at least one write.

A public signature may name visible fields and declared parts. Every step into
an opaque record in a public signature must use a declared part, even in the
defining unit. The same restriction applies outside the record's unit at any
visibility (PROG-2). Such a part ends the path. Private fields omitted from
the record's parts remain available to a whole receiver in its defining unit.

```hirsel
fn len(xs: List[u64]) -> u64 { list.len(xs) }
fn add(mut xs: List[u64], x: u64) { list.push(mut xs, x) }
fn eat(take xs: List[u64]) {}
fn use_all(take xs: List[u64]) { let n = len(xs); add(mut xs, n); eat(take xs) }
```
```hirsel
fn eat(take xs: List[u64]) {}
fn f(take xs: List[u64]) { eat(xs) }                      // refused: OWN-7, needs take xs
```
```hirsel
fn f(s: String) -> String { s }                           // refused: OWN-7, at s: a view
```
```hirsel
fn g(bytes n: u64) -> u64 { n }
fn f() -> u64 { g(8) }                                    // refused: OWN-7, needs bytes 8
```
```hirsel
type Size = Exact(u64) | Unknown
fn f() -> Size { Exact(bytes 3) }                         // refused: OWN-7, a payload is not bytes
```
```hirsel
fn f(mut x: u64) { let y = mut x }                        // refused: OWN-7, mut outside an argument
```

### OWN-8: Views

`view p` makes a read-only **view** of the live place `p`, of type `View[T]`. A binding
stays in scope until its lexical end. An ordinary immutable view
requires the storage only through its last reachable use. You may change or move the owner
when no path from that action can still observe the view. This includes uses through a
projection, another binding, a pattern, an anchored result or a captured callback.
A plain copy observes the value at evaluation, even if its bits are read later.

Some views have an explicit extent.

- held by the scrutinee of a `match`, `if let`, `while let` or `let`, `let .. else`
  included: while its patterns and guards are tested. Once a pattern and its guard
  succeed, it lasts only as a binding that reaches it does, for that binding's extent; it
  does not last into an `else`, a `let .. else` block, an arm that binds nothing from it,
  or the code after a `while let` stops matching;
- otherwise a temporary: to the end of its statement; in an `if` or `while` condition or
  an operand of `&&` or `||`, to the end of that condition or operand; in a match arm's
  expression, to the end of the arm unless the arm's value reaches it; in a block's tail, to the block's exit unless the block's
  value reaches it ([LANG-6](language.md#lang-6-evaluation-order));
- a parameter view: for the call;
- a scoped value given to a `take` parameter: through the later arguments and the call.

What `?` or `?=>` takes out of a value keeps the anchors of that value, so a block that ends in
`rows(xs)?` gives a value that reads `xs`, and `xs` may not be a local of that block.

A view of a record reads its fields as views, and a view of a `Box`, `Rc`, `Arc` or `Shared`
reads as a view of its payload, with the same anchors. Such a **holder** is used as itself wherever
its own type fits, and wherever it does not, through its payloads, outermost first, as far
as the first type that fits: for an argument or value whose expected type is fixed
([LANG-11](language.md#lang-11-typing-is-local)), that type; for a field or index step on it
and for a match arm whose pattern is a constructor, literal or tuple pattern, the first
payload that is not a holder. A bare name or `_` binds the holder itself, and `view b` views
the holder, which reads the same way. A match has no expected type, so its
patterns decide. Ownership stays with the holder, which is viewed for the binding's extent
(OWN-15), and a `Box`'s payload is a writable place where the `Box` is (OWN-12), so `mut b`
lends it where `mut T` is expected; a payload reached through an `Rc`, `Arc` or `Shared` on the
way is not one. Reading through a holder never fixes a bare type parameter `T` (so `Arc[X]` meets `T` as `Arc[X]`, not `X`); when the expected parameter type is a structured non-holder type such as `List[I]` or `Readers[V]`, reading through the holder unwraps to match that structure and fixes its type arguments. A core operation may return a view of part
of an argument's storage that its signature names (a sub-range, `string.slice`; the same
bytes at another type, `string.as_bytes`): such a **sub-view** is a view with the anchors
and freezes of a view of the whole argument (OWN-20). There is no mutable view: a
parameter or local written `View[T]` without an anchor is never writable, whatever `T` is,
so a `mut` one is refused where it is declared and an assignment to a `take` parameter
written that way is refused. A `mut` parameter that replaces its view is written
`mut v: Option[View[T]]`; [OWN-19](#own-19-scoped-values) covers a slot whose type names
its anchor. While a view lives, no permitted operation, through the view or through any
other alias, writes, moves or frees storage the view exposes, a view in a result anchored
to a `mut` parameter (OWN-20) included; an operation given a view may still change hidden
bookkeeping that no view exposes: a counted holder's count, a channel's queue, a region's
bookkeeping, the host. A log's entries and a cell's payload ([MEM-29](memory.md#mem-29-append-only-logs-and-task-local-cells)) are such state. Where a plain `T` is expected, a `View[T]` of a
plain `T` reads as the value. A region value used where a view is expected is that view
([OWN-25](#own-25-region-values-are-read-as-views)).

```hirsel
type Inbox { items: List[String] }
fn sum(m: Inbox) -> u64 {
  let items = view m.items
  list.len(items)
}
```
```hirsel
type Inbox { items: List[String] }
fn f(mut m: Inbox) -> u64 {
  let items = view m.items
  list.clear(mut m.items)                       // refused: OWN-10, items is read below
  list.len(items)
}
```
```hirsel
type N = Num(i64)
fn ev(n: N) -> i64 { match n { Num(x) => x } }
fn f() -> i64 { let b = box.new(Num(6i64)); ev(b) }
fn g(b: Box[Option[u64]]) -> u64 { match b { Some(x) => x, None => 0 } }   // Some reads the payload
fn h(b: Box[u64]) -> u64 { match b { x => x } }                            // x is the Box, read as u64
fn grow(mut b: Box[List[u64]]) { list.push(mut b, 1) }
fn deep(b: Box[Box[N]]) -> i64 { ev(b) }                    // reads through both holders
fn mixed(b: Box[Rc[N]]) -> i64 { match b { Num(x) => x } }  // Num reads the N
```
```hirsel
type P { n: u64 }
fn set(mut b: Box[Box[P]]) { b.n = 1 }
fn bump(mut b: Box[Rc[P]]) { b.n = 1 }                      // refused: OWN-12, P is reached through an Rc
```
```hirsel
fn total(mut xs: List[String]) -> u64 {
  let mut n: u64 = 0
  let mut i: u64 = 0
  while let Some(s) = list.get(xs, i) { n += string.byte_len(s); i += 1 }
  list.clear(mut xs)
  n
}
```
```hirsel
fn last_len(xs: List[String]) -> u64 {
  let mut last: Option[View[String]] = None
  let mut i: u64 = 0
  while let Some(s) = list.get(xs, i) {
    last = Some(s)
    i += 1
  }                                             // refused: OWN-17, last keeps s past its iteration
  0
}
```

### OWN-9: Overlap

Two places overlap when one is a prefix of the other, when they differ first at two
indexes of the same sequence, or when they differ first at the payloads of two different
variants of the same value. Two different fields of one record, or of one variant, do not
overlap, and neither do two columns of one `Columns`. Index operands are
evaluated left to right into temporaries before the places are compared, and so is a
by-value argument of scalar type, whatever expression gives it: `f(mut t, t.root)` and
`f(mut t, int.widen(t.root))` read `t.root` before the call, as `let r = t.root` on the
line before would. Its reads and the views its own calls take cross the call's `mut`
arguments; a loan, move or write it makes, such as `f(mut t, g(mut t))`, and a view it
keeps past its own call are still compared. A view that one argument, field, tuple item or
comparison operand yields, or that the result of its call is anchored to, is held while the
later ones run. A by-value argument of any other type, such as
a `List` or a record, is compared as a place, and so is any argument against a `mut` capture
that a callable argument of the call reserves. This one
relation governs views, reservations, `mut` loans, moves, assignments, replacements,
arguments of one call and captures.

A part member starts at a live field. Each intermediate field must itself be an
inline record. A leaf may have any type. Paths stop at an index, indirection,
sum, tuple or view. A wrapper may forward a visible part of another unit's
opaque record as its final step. Expand parts to concrete field paths.
Within a record's declarations and separately within a parameter refinement,
no two expanded paths may be equal or one a prefix of the other. This includes
members of a single part.

At a call, append each permitted path to the actual place. Two accesses conflict
when their places overlap and at least one writes. A whole read can coexist
in an inferred summary with writes to particular descendants. Shared reads
can coincide. Only a write path has exclusive access to its place and owned
storage, including a buffer it owns. A whole write makes the entire place
exclusive. The compiler may assume nothing
about storage that values only refer to, which two arguments can share: `Rc` and `Arc`
payloads, region and compact storage, map and queue storage.

```hirsel
type Pair { left: List[u8], right: List[u8] }
fn swap_halves(mut p: Pair) { list.append(mut p.left, p.right) }   // distinct fields
```
```hirsel
fn f(mut xs: List[List[u8]], i: u64, j: u64) {
  list.append(mut xs[i], xs[j])                   // refused: OWN-9, xs[i] and xs[j] overlap
}
```
```hirsel
fn same(mut s: String) -> bool {
  s == { s = string.new(); "x" }                  // refused: OWN-9, s is still compared
}
```

### OWN-10: Freezes

A live view **freezes** every place in its anchor set. Moving, lending `mut`,
assigning, replacing, destructuring or dropping an overlapping place conflicts if any
holder can still observe the storage. The refusal points to that action, the borrow
and the reachable use or contract requiring it. A call conflicts with a live view
where a write path overlaps a frozen place. A view anchored to `r.data` survives
a call permitted to read `data` and write only `cursor`. A whole write still
conflicts, even if a public callee happens to change only the cursor. A slot
declared `in r.data` freezes those same paths for its contracted extent (OWN-19).

Check each access against the parameter's permissions, including captured uses,
calls, error exits and cleanup. A read needs a covering read or write path.
A write needs a covering write path. Assignment, replacement and taking a mutable
loan count at the operation even when the body restores the original value.
A permission covers its descendants. Reading a field through a projection
does not by itself read all its siblings.

Each arm starts with its own continuation. Before the choice either arm can run.
Two tests of the same predicate are separate choices. A result carries the dependencies
of its declared anchors. A callback can be activated again, including during a call
that also activates a sibling callback. A pending view argument remains live through
the call. A scalar argument finishes at its evaluation point (OWN-9). A move happens
at the moving argument, even when later arguments have yet to run.

Written anchor promises (OWN-19), views retained by mutable slots, mutable pattern
loans, iteration sources and private payload loans keep their contracted extents.
Parameters and returned views keep their declared boundaries (OWN-20). A view
that escapes the scope of its anchor is refused at that scope's closing `}`, or at the
block value or `return` that carries it out, however the view was bound.
On every exit edge views end before owner cleanup
([FAIL-8](failure.md#fail-8-exit-edge-cleanup)). An immutable scoped value's
owned fields still drop in lexical order. This cleanup cannot read its borrowed fields.
A view of a region value is anchored to its
region, not to a place, and freezes nothing: region storage is never written.

```hirsel
type Inbox { items: List[String] }
fn f(mut m: Inbox) -> u64 {
  let items = view m.items
  let n = list.len(items)
  list.clear(mut m.items)
  n
}
```
```hirsel
fn g() -> bool { let b = { let xs: List[u64] = list.new(); match list.get(xs, 0) { Some(_) => true, None => false } }; b }
```
```hirsel
type T { name: String }
fn h(take t: T) { if t.name == "x" { let T(name: _) = take t } }
```
```hirsel
fn count(mut m: Map[u64, String], k: u64) -> u64 {
  if let Some(s) = map.get(m, k) { string.byte_len(s) } else { map.insert(mut m, k, string.new()); 0 }
}
```
```hirsel
fn reset(mut m: Map[u64, String], k: u64) -> u64 {
  match map.get(m, k) {
    Some(s) => { map.insert(mut m, k, string.new()); string.byte_len(s) }   // refused: OWN-10, s views m
    None => 0
  }
}
```
```hirsel
type Inbox { items: List[String] }
fn f(take m: Inbox) -> Inbox { let v = view m.items; let _ = list.len(v); m }
```
```hirsel
fn first(s: List[String]) -> Option[View[String]] in s {
  let owned = clone(s)
  let Some(x) = list.get(owned, 0) else { return None }
  Some(x)
}                                                         // refused: OWN-10, owned ends here
```
```hirsel
fn f(take o: Option[String]) -> u64 {
  let v = match o { Some(take s) => view s, None => return 0 }   // refused: OWN-10, s ends with its arm
  string.byte_len(v)
}
```
```hirsel
fn f() -> u64 { let n = string.byte_len({ let s = string.new(); view s }); n } // refused: OWN-10, at the inner block's }
```

### OWN-11: Call arguments

Each argument of a call is **reserved** from its evaluation until the call completes. A
`mut p` argument reserves the read and write paths on `p` given by LANG-8.
Later arguments must respect those reservations under OWN-9. A view argument
freezes its read paths from its evaluation (OWN-10). Within the permitted paths,
the callee may read through a `mut` parameter, assign, replace and lend it on.
Taking the parameter or a place under it is refused. When the call ends, by return or failure, the caller's place holds
whatever value was last installed ([T2.5](#own-26-the-transition-table)).
A value installed through a `mut` parameter, or into a place under it, reads only anchors
the caller's place already has: the parameter itself, its parts and sub-views of them, as
OWN-20 counts them, and the regions its type names. Anything else is refused here, at the
assignment, so the caller's place keeps its anchor set (OWN-19) across the call. A scoped
callback installed so is therefore the parameter's own value or a part of it, or captures no
slot of the callee, which every callback stored there would outlive (OWN-21), so the
caller's place also keeps its capture descriptor across the call.

When a call's result is anchored to a `mut` parameter (OWN-20), the call's completed return
(after the callee's cleanup and the delivery of its pending result,
[FAIL-9](failure.md#fail-9-pending-results)) turns the reservation of the result's anchor paths
into a freeze (OWN-10) with no program step between, whatever variant is returned. The
freeze opens as that call expression completes, before a later argument, field or operand
is evaluated, and lasts for the result's extent like any scoped result's, a discarded
result's statement temporary included. A call that fails delivers no result and leaves no
freeze.

```hirsel
fn reset(mut xs: List[u64]) { xs = list.new() }
scoped type Cursor { input: View[Bytes], pos: u64 }
fn skip(mut c: Cursor) { c = Cursor(input: c.input, pos: c.pos + 1) }
fn reset_cb(mut dst: scoped fn(u64) -> u64) { dst = fn(x: u64) -> u64 { x } }
```
```hirsel
fn put(mut out: Option[View[String]], t: String) {
  out = Some(view t)                                        // refused: OWN-11, t is not an anchor of out
}
```
```hirsel
fn replace_cb(mut dst: scoped fn(u64) -> u64, take next: scoped fn(u64) -> u64) {
  dst = take next                                           // refused: OWN-11, next is not an anchor of dst
}
```
```hirsel
fn wrap_cb(mut dst: scoped fn(u64) -> u64) {
  dst = scoped fn(x: u64) -> u64 { dst(x) + 1 }             // refused: OWN-21, dst does not outlive the callback
}
```
```hirsel
fn steal(mut xs: List[u64]) -> List[u64] { take xs }       // refused: OWN-11
```

### OWN-12: Assignment

A **writable place** is a slot that is writable ([OWN-5](#own-5-availability)), or a
field, tuple component, `List` element, `Inline` element or `Box` payload of a writable place, or the
payload of the variant a `mut` pattern binding selected in it ([OWN-15](#own-15-match-on-an-owned-value)); nothing
reached through a view, a counted value or a region value is one. There are two exceptions,
each reached as a callback's `mut` parameter, which is a writable slot: an `Rc` or `Arc`
payload lent by `rc.with_unique` or `arc.with_unique` ([MEM-15](memory.md#mem-15-arc)),
only after the count has been found to be 1, and a cell's payload lent by `cell.with`
([MEM-29](memory.md#mem-29-append-only-logs-and-task-local-cells)), whose callback can name the cell by no other path. `q` must be a writable
place, except that a `let` slot declared without an initializer is assigned while it is
uninit. Any other assignment is refused here, at `q`.
`q = e` resolves the writable place `q`, evaluates `e`, installs the value and drops the old
one, by rows T3.1 to T3.4 of the [transition table](#own-26-the-transition-table). From the
resolution of `q` until the install, `q` is reserved: `e` may read and view places
overlapping `q`, but may not move, assign, replace, destructure, lend `mut` or drop any of
them, so a failure in `e` leaves `q` unchanged. The exception is a whole variable assigned
with `=`: its slot stays where it is, so it is not reserved, and `e` may move it where any
expression could, as in `x = f(take x)`, assign it or lend it `mut`. The new value is
installed in the slot as `e` left it, by T3.4 if it was moved, and if `e` fails, what `e` did
to the variable stands. The new value is installed before the old one
is dropped and belongs to `q` from then on: if the old value's finalizer fails, `q` holds the
new value and its owner cleans it up as usual. An index inside `q`, or inside any place
read, holds the element, `Box` or counted payload it indexes in the same way until the index
is evaluated ([OWN-9](#own-9-overlap)). `q` must not overlap a frozen place.
Compound assignment (`+=`) is plain-only: it resolves `q` once, reads its old value,
evaluates the right side, computes, and installs.

```hirsel
fn f(mut s: String) { s = string.from("new") }  // old s dropped at install
fn dashed(take s: String) -> String { string.push(mut s, "-"); s }
fn g(take s: String) -> String {
  s = dashed(take s)                            // s is moved, then set again
  s
}
```
```hirsel run
resource type Job { a: i64, b: i64 }
  drop(j) { let _ = j.a / j.b }
fn job(a: i64, b: i64) -> Job {
  match Job(a: a, b: b) { Ok(take j) => j, Error(_) => fail("capacity") }
}
fn swap() {
  let mut q = job(1, 0)
  q = job(-9223372036854775808, -1)       // the old job fails with Division
  fail("never runs")
}                                         // then q's new one fails with Overflow
pub fn main() -> Result[(), Exit] {
  let Ok(Error(causes)) = isolate(swap) else { return Error(Exit(status: 1)) }
  let mut seen = ""
  for c in causes {
    let name = if let Division = c.kind { "Division " } else if let Overflow = c.kind { "Overflow " } else { "?" }
    string.push(mut seen, name)
  }
  assert(seen == "Division Overflow ")
  Ok(())
}
```

Output:

```text
```

Outcome: success.

```hirsel
fn f(mut xs: List[u64]) { xs[0] = { xs = list.new(); 7 } }  // refused: OWN-12, xs is reserved
```
```hirsel
fn f(x: u8) -> u8 { let y = x; y = 3; y }                 // refused: OWN-12, y is not writable
```

### OWN-13: replace

`replace(mut q, take v)` installs `v` in the live place `q` and returns the old value
without finalizing it ([T3.5](#own-26-the-transition-table)). It is the way to move a value
out of a field.

```hirsel
type Person { name: String, age: u64 }
fn pop_name(mut p: Person) -> String { replace(mut p.name, string.new()) }
```

### OWN-14: No partial moves

`take` of a part (`r.f`, `t.0`, `xs[i]`) is refused. A part that copies is written bare. For
one that moves, use `replace` or a whole destructure:
the refusal names the part, as a read of `r.f` that would move it (a tuple `(a.x, a.y)`
built from moving fields), and offers its copy `clone(r.f)` or a view of it.
The value of a block, `if`, `match` arm or `break` leaves the block's own locals behind, so a
bare part of one of them would move that part and is refused wherever the value goes. A part
that copies, a whole local, and a part of something that outlives the block are unaffected,
except that the subject of a `match` moves what its block ends in (OWN-6): where `r` is an owner
and `r.f` moves, `match ({ r.f })` is refused, and `match r.f` reads it in place. A tested
temporary that the value reaches lives as long as the value
([LANG-6](language.md#lang-6-evaluation-order)), so what only reads the value reads a bare part
of that temporary in place. A name that its arm takes on any path is the arm's own on every path,
so a bare part of it is refused.
`let T(a, b, ..) = take r` (whole destructure) marks `r` moved, makes each bound field an
owner of the enclosing scope in pattern order, then drops the omitted fields in
declaration order ([T3.7](#own-26-the-transition-table)). A resource is destructured only in
its defining module; a transparent type anywhere it is visible.

`take r with { f: e, ... }` builds a value of the same record type. It evaluates
each override in written order with the whole source slot live and readable. Each
override has its field's instantiated type as its expected type. Every override
names a distinct live field. The source must be a whole owned slot for a record
whose fields are visible here. A resource record can be updated in its defining
module, reusing its block. Region values cannot be consumed this way.

After all overrides return, the update moves the source whole, transfers its
unlisted fields without cloning them, and drops the replaced fields in declaration
order. The same move applies to records of plain fields. If an override exits
early, the source is still live on that edge. If a replaced field's drop fails,
cleanup drops the remaining replaced fields in order, followed by the new record.

```hirsel
type Person { name: String, age: u64 }
fn name_of(take p: Person) -> String { let Person(name: n, ..) = take p; n }
```
```hirsel
type Person { name: String, age: u64 }
fn name_of(take p: Person) -> String { take p.name }      // refused: OWN-14
```
```hirsel
type Person { name: String, age: u64 }
fn age_of(p: Person) -> u64 { take p.age }                // refused: OWN-14, p.age copies
```
```hirsel
type Person { name: String, age: u64 }
fn person() -> Person { Person(name: "Ada", age: 36) }
fn letters() -> u64 { string.byte_len({ let p = person(); p.name }) }   // refused: OWN-14
```
```hirsel
type Person { name: String, age: u64 }
fn person() -> Person { Person(name: "Ada", age: 36) }
fn letters(o: Person) -> u64 {
    let copied = string.byte_len({ let p = person(); clone(p.name) })
    let whole = string.byte_len({ let p = person(); let Person(name: n, ..) = take p; n })
    copied + whole + string.byte_len({ o.name }) + { let p = person(); p.age }
}
```

### OWN-15: Match on an owned value

`match p { .. }` on a live own place views it while patterns and guards are tested; a
guard sees only views. An arm whose pattern binds with `take` (`Some(take x)`) moves `p`
when that arm is chosen, and only then: every part the arm binds becomes an owner of the
arm, and the rest is dropped as in a whole destructure (OWN-14). Other arms bind views for
the arm. A wildcard arm may move the whole scrutinee into the match result. On that path
the result owns the value, and scope cleanup skips the moved scrutinee (OWN-18).

An `if let` guard sees the bindings as views. A taking pattern moves the scrutinee
only on the branch where the pattern matches and the guard holds. Testing alternatives
creates no mutable loan. A mutable binding lends the projection selected by the
first matching alternative. Within an alternative, simultaneous loans of overlapping
projections are refused under OWN-9. A direct access to the scrutinee must be valid
for every projection that the chosen binding could name. Storing through the binding
must respect the original anchors of each possible destination.

`let p = e` with an owning `e` is a whole destructure; with a view, its bindings
are views, and `take` under a view is refused, as it is on a part whose type is declared
`View[T]` in an owned value. A tuple scrutinee whose items are `view`s of
places, or call results beside at least one such view, is a tuple of views: every part binds a
view, a call result's part included, and the call result is held until its scope ends and then
dropped, so `take` of any of its parts is refused. An arm that reads through a holder (OWN-8)
binds views of the payload, plain or own, and `take` in it is refused here, at the `take`:
`box.unbox(take b)` moves a payload out.

A `take mut x` binding creates a writable owning slot after the pattern and guard
succeed. It follows the same whole-scrutinee transfer as `take x`, including for owned
temporaries. The guard sees the original value through a view. A `take mut` binding
cannot take through a view or appear alongside a lending `mut` in the same pattern.

A binding written `mut x` under a constructor or tuple pattern of a `match` arm, an `if
let` or a `while let` names the place it matches in the scrutinee; nothing is moved,
copied or dropped, and the scrutinee stays its owner. This is the one way to write a variant
payload in place. The scrutinee must be a writable place (OWN-12), an index or a `Box`
payload included; a `mut` binding of a temporary or of a place reached through a view, a
counted value or a region value is refused here, at the binding. A `mut` binding that is an
arm's whole pattern or is in a `for` pattern is refused, and one in a `let` or `let .. else`
pattern is a new local, not a place ([LANG-17](language.md#lang-17-match)). The scrutinee's
place, its indexes evaluated, is resolved once. Patterns and guards are tested through views
as above, and a guard sees `x` as a view; once the arm is chosen and its guard has
succeeded, those views end and the arm lends each `mut` place to its binding until the arm
ends. A chosen pattern that both takes and lends is refused here, at the later binding.

While the arm lasts, `x` is held as a `mut` parameter is (OWN-11): through it the arm reads,
assigns, replaces and lends `mut`, and `take` of `x` or of a place under it is refused there.
If `x` names a `Box[T]`, passing `mut x` to a `mut T` parameter lends the boxed payload
in place (OWN-8). The scrutinee still owns the box when the call returns.
Every other read, view, loan, move, assignment, replacement or drop of a place that
overlaps the lent one (OWN-9) is refused at OWN-9, a scalar read included: assigning a
new variant to the scrutinee or to a place above it, or pushing to the `List` that holds
it. A place that does not overlap it, such as another field of the record
that holds the scrutinee, stays usable. A view or loan of `x` is a view or loan of the
lent place, so a scoped result anchored to `mut x` freezes that place, which stays frozen
after the arm while the result lives (OWN-20).

The loan is checked, not run: it adds no allocation, step, cancellation point, replay event
or drop flag (OWN-18), and `x` owns nothing. When the arm ends, by its value, an exit, a
failure or a cancellation, the loan ends, and the payload place holds whatever value was
last installed through `x`; the scrutinee's owner cleans it as usual
([FAIL-8](failure.md#fail-8-exit-edge-cleanup)). Rust's `match &mut e { V(x) => .. }` is
the nearest precedent; Swift's `inout` exclusivity is the same rule for a parameter.

```hirsel
fn unwrap_or_empty(take o: Option[String]) -> String {
  match o { Some(take s) => s, None => string.new() }
}
```
```hirsel
fn k(take b: Box[Option[String]]) -> String {
  match b { Some(take s) => s, None => string.new() }  // refused: OWN-15, take through a Box
}
```
```hirsel
fn f(take o: Option[String]) -> String {
  match o { Some(s) if string.byte_len(s) > 0 => take s, Some(_) | None => string.new() }  // refused: OWN-15
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn bump(mut src: Source) {
  match src { Text(mut s) => string.push(mut s, "!"), Count(mut n) => { n += 1 } }
}
fn first_text(mut xs: List[Source]) {
  if let Text(mut s) = xs[0] { s = string.from("first") }
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn long(src: Source) -> bool { match src { Text(s) => string.byte_len(s) > 3, Count(_) => false } }
fn bump_long(mut src: Source) {
  match src { Text(mut s) if long(src) && string.byte_len(s) > 3 => string.push(mut s, "!"), Text(_) | Count(_) => {} }
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn grew(mut s: String) -> bool { string.push(mut s, "!"); true }
fn lend_early(mut src: Source) {
  match src { Text(mut s) if grew(mut s) => {}, Count(_) => {} }   // refused: LANG-17, a guard lends mut
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn bump_view(src: Source) {
  match src { Text(mut s) => string.push(mut s, "!"), Count(_) => {} }   // refused: OWN-15, src is a view
}
```
```hirsel
type Pair = Both(String, Option[String])
fn mixed(mut p: Pair) {
  match p { Both(mut a, Some(take b)) => {}, Both(_, None) => {} }   // refused: OWN-15, takes and lends
}
```
```hirsel
type Source = Text(String) | Count(u64)
type Lines { input: Source, buffer: String }
fn retag(mut l: Lines) {
  match l.input {
    Text(mut s) => { string.push(mut l.buffer, "x"); l.input = Count(0) }   // refused: OWN-9, at l.input
    Count(_) => {}
  }
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn grow_list(mut xs: List[Source]) {
  match xs[0] { Text(mut s) => list.push(mut xs, Count(0)), Count(_) => {} }   // refused: OWN-9
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn steal(mut src: Source) -> String {
  match src { Text(mut s) => take s, Count(_) => string.new() }   // refused: OWN-11
}
```
```hirsel
fn keep(mut o: Option[String]) -> String {
  match o { Some(mut s) => replace(mut s, string.new()), None => string.new() }
}
```

### OWN-16: Joins

Where control flow merges (after `if`, `match`, a labelled block or a loop exit), a slot's
state is the join of its incoming states. A `break`, `continue` or `return` carries its
state to its own target's join and contributes nothing to the join after the construct it
leaves; so does a call returning `Never`.

| ⊔ | uninit | live | moved | maybe |
|---|---|---|---|---|
| uninit | uninit | maybe | moved | maybe |
| live | maybe | live | maybe | maybe |
| moved | moved | maybe | moved | maybe |
| maybe | maybe | maybe | maybe | maybe |

A maybe slot cannot be read, viewed, lent or moved; to consume conditionally, use an
`Option`. It can be assigned (OWN-12) and is cleaned by its flag (OWN-18).

```hirsel
fn f(take s: String, c: bool) { if c { let _ = string.into_bytes(take s) } }   // s is maybe
```
```hirsel
fn f(take s: String, c: bool) -> String { if c { let _ = string.into_bytes(take s) }; s }
                                                          // refused: OWN-16, s is maybe
```

### OWN-17: Loops

The state of every slot at a loop head is its state on entry; a `for take` source is moved
before the head. Every `continue` and the end of the loop body must leave every slot
declared outside the loop in its entry state, and may not end a view or anchor that was live
at the head: a slot moved in the body must be reassigned before the
back edge. A refusal is reported at the `continue`, or at the closing `}` of the body, whose
edge breaks this; the change it undoes is a secondary site
([PROG-7](diagnostics.md#prog-7-one-rule-one-site)). A scoped slot declared outside the
loop reaches every back edge with the anchor set it had at the head, and a scoped callback
with the same capture descriptor (OWN-21). Each captured slot must have exactly the
same normalized read and write paths. Sort each set by field path, retaining a path
only once and removing descendants of a retained path in that set. Remove reads
covered by a write. A read of an ancestor stays when only a descendant is written.
Reassigning the callback to an equal descriptor is accepted. A different set is refused
at that edge. A `while` condition's false edge and
each `break` merge into the loop's exit state by OWN-16. An outer view is needed across a back edge if another turn can read it.
A fresh binding on each turn ends demand for the previous binding. A `break` follows
the loop exit. A `return` and the error edge of `?` follow the function exit.
Iteration itself reads its source for the whole loop, including through a reborrow.

```hirsel
fn drain(mut q: List[String]) {
  let mut cur = string.new()
  while list.len(q) > 0 {
    let _ = string.into_bytes(take cur)
    cur = match list.pop(mut q) { Some(take x) => x, None => string.new() }
  }
}
```
```hirsel
fn f(take s: String) { loop { let _ = string.into_bytes(take s) } }   // refused: OWN-17, at the body's }
```
```hirsel
fn each(xs: List[u64], f: scoped fn(u64)) {}
fn twice(xs: List[u64]) -> u64 {
  let mut total: u64 = 0
  let mut add = scoped fn(x: u64) { total += x }
  let mut i: u64 = 0
  while i < 2 {
    each(xs, add)
    add = scoped fn(x: u64) { total += 2 * x }
    i += 1
  }
  total
}
```
```hirsel
fn each(xs: List[u64], f: scoped fn(u64)) {}
fn split(xs: List[u64]) -> u64 {
  let mut a: u64 = 0
  let mut b: u64 = 0
  let mut add = scoped fn(x: u64) { a += x }
  let mut i: u64 = 0
  while i < 2 {
    each(xs, add)
    add = scoped fn(x: u64) { b += x }
    i += 1
  }                                       // refused: OWN-17, add captures b, not a
  a + b
}
```

### OWN-18: Drop flags

A slot is **flagged** when it reaches maybe at any join, label exit or loop exit. Its flag
is cleared at scope entry, set at each initialization or assignment and cleared at each
move or destructure. Cleanup drops a live slot, tests a maybe slot's flag, and skips a
moved or uninit one ([FAIL-8](failure.md#fail-8-exit-edge-cleanup)). Flags are not
observable except through cleanup.

### OWN-19: Scoped values

A **scoped** value (OWN-3) carries an **anchor set**: the places or regions it reads from.
It may be bound, passed as an argument, matched, compared and `?`-propagated while its
anchors are live and frozen. It may not be:

- a type argument of a user-declared generic (built-in `Option`, `Result` and tuples
  accept it);
- a field of an own or resource type, refused at the field, or an element of a
  collection;
- captured by an owning closure, sent, or returned past its anchor.

A helper may accept `Result[store.TxRows[K, V], E]` by naming the scoped cursor in
its signature. The cursor still borrows its transaction, and `K`, `V` and `E` can
be type parameters. For a helper that accepts `Result[T, E]`, inference would make
the cursor its `T`. OWN-19 refuses that argument even if the helper consumes the
cursor and returns an owned value.

A slot whose written type names its anchors, one as in `let mut x: Option[View[T]] in xs =
None` or several as in `let mut p: (scoped fn(u64) -> u64) in n, m = ..`, as a result type
does (OWN-20), has exactly that anchor set for its whole extent, whatever it holds: each anchor is frozen from the declaration on (OWN-10), even while the slot holds
`None`, and a value assigned to it or initialising it may read only those anchors, a part
or sub-view of one included, or it is refused there. Its set is then the same at a loop's
head and at every edge (OWN-17), so a loop may keep a view it finds; a slot without a
written anchor starts with its initialiser's set, which is why `last_len` (OWN-8) is
refused and `last` below is not. A scoped `take` or view formal starts with the anchors its
written type names, not with itself: `take b: Body in input` reads `input`, so a result
anchored to `input` may hold `b` or a part of it (OWN-20). The anchor of such a formal, a
`mut` one included, is a region or another parameter that is borrowed, neither `mut` nor
`take`, and any other name is refused at the formal. A call may give the formal only what its
argument for that anchor lends, or static data, or it is refused at the argument; an argument
for a `mut` formal also reads all of that anchor already, since the callee may store any part
of it there. A scoped callback slot with a written anchor may so be
assigned a callback that captures that anchor as a view, even while it holds one that
captures nothing (`pick`); a `mut` capture of the anchor is refused where it is activated,
the anchor being frozen (OWN-10). Only a body that can name the anchor builds such a
callback: a callee given the slot through a `mut` parameter names none of its caller's
slots, and a capture of its own slots is refused (OWN-21).

```hirsel
fn last(xs: List[String], n: u64) -> Option[View[String]] in xs {
  let mut found: Option[View[String]] in xs = None
  for s in xs { if string.byte_len(s) == n { found = Some(s) } }
  found
}
```
```hirsel
type Note { tag: String }
scoped type Word { text: View[String] }
fn word(n: Note) -> Word in n { Word(text: view n.tag) }
fn same(k: Note, take w: Word in k) -> Word in k { take w }
fn both(k: Note, n: Note) -> u64 {
  let a = same(k, word(k))
  let b = same(k, word(n))                      // refused: OWN-20, word(n) does not read k
  string.byte_len(a.text) + string.byte_len(b.text)
}
```
```hirsel
fn pick(n: List[u64], c: bool) -> u64 {
  let mut cb: (scoped fn() -> u64) in n = fn() -> u64 { 0 }
  if c { cb = scoped fn() -> u64 { list.len(n) } }
  cb()
}
```
```hirsel
fn grow(take n: List[u64]) -> u64 {
  let mut cb: (scoped fn() -> u64) in n = fn() -> u64 { 0 }
  cb = scoped fn() -> u64 { let _ = list.push(mut n, 1); 0 }
  cb()                                                    // refused: OWN-10, n is frozen
}
```
```hirsel
fn last_local(xs: List[String]) -> u64 {
  let mut found: Option[View[String]] in xs = None
  for s in xs {
    let t = string.new()
    found = Some(view t)                        // refused: OWN-19, t is not an anchor of found
  }
  0
}
```
```hirsel
fn longest(a: String, b: String) -> u64 {
  let pair = (view a, view b)
  if string.byte_len(pair.0) > string.byte_len(pair.1) { string.byte_len(pair.0) } else { string.byte_len(pair.1) }
}
```
```hirsel
fn keep(xs: List[String]) -> List[View[String]] { list.new() }  // refused: OWN-19
```

### OWN-20: Scoped results name their anchor

A result written `in source(p)` borrows only storage already borrowed by the
scoped parameter `p` on entry, or static data. The declaration, including an
uninstantiated generic, must establish this for every borrowed part on every
return path. Projection, binding, assignment, a call or wrapping a payload
preserves its origins. A view of an owned field still borrows its owner.
Neither that field, a local owner nor an unknown origin satisfies this promise.
Use `in p` when the result may also borrow the reader or its owned scratch.

The caller supplies a borrowed scoped argument. Each write path remains exclusive
during the call (OWN-9). The result keeps all the argument's incoming borrowed
roots, including every root of a multi-input reader, without adding the
reader itself. Each root stays frozen through the result's last use (OWN-10).
A separate loan of the reader still applies. Advancing, replacing or ending
the reader cannot change an earlier result's roots. The rules for storing
borrows, region escape and lexical destruction are unchanged. The selector
appears only on a function result. In `in source`, `source` is an ordinary name.

```hirsel
fn first(input: Bytes) -> Result[View[Bytes], std.cursor.Error] in input noalloc {
    let mut c = std.cursor.new(input)
    std.cursor.take_bytes(mut c, 1)
}
```

A result that can borrow a place directly writes its anchors in the result type, `View[T] in
p` for one, `R[in a, in b]` for a scoped type with several. Each names a view parameter, a
`mut` parameter, or a region whose region values the result reads. A direct view result
needs a borrowed parameter as its anchor even in a generic declaration. A region
anchor is a single name. A region parameter alone provides no access to a field
hidden by a scoped type.

A dotted anchor such as `in r.data` starts at a borrowed record parameter.
Apply the visibility and path rules of OWN-7 and OWN-9. Every expanded result
path must be covered by the parameter's permissions when refined. This applies to
views, views inside `Option`, `Result` or tuples, and scoped results including
`R[in r.a, in r.b]`. Check every returned borrow against its declared origin on
every exit. The caller substitutes the actual place for each root and freezes
the resulting paths for the result's extent. The freeze starts at evaluation for
a view argument (OWN-10) and at completed return for a `mut` argument (OWN-11).
The result may denote the anchored place, a field, element or payload of that place,
or a sub-view obtained from it through any number of projections or calls, including
core operations (OWN-8). It keeps the anchors and region roots that place already has.
For example, passing `mut x.f` for `r` with result `in r.data` freezes `x.f.data`.
The result is a scoped value and copies as OWN-3 says. The root must be written. LANG-8 allows inference
of more precise paths within that root for private and package functions. A missing or wrong anchor
is refused at the written result type. While the result lives, its anchored argument may
still be read and viewed, as any frozen place may, and nothing writes, moves or frees what
the result exposes (OWN-8). An actual `mut x` for a `mut` pattern binding `x` (OWN-15)
is the payload place it names: the freeze lands on that place of the scrutinee and lasts
for the result's extent, past the arm when the result leaves it, so the scrutinee and the
places above it are not assigned, moved or dropped until the result ends. A call that fails
delivers no result and leaves no freeze.

A tuple or `Result` may lend some parts and own others, as `(View[T], U) in p` does. The
caller owns the parts whose written type is not a view, so a value that only lends such a part
is refused (OWN-8): take it apart and `clone` that part. Branches that meet in one tuple or
`Result` agree on which of its parts they lend (LANG-11).

```hirsel
type T { name: String, note: String }
fn both(t: T) -> (View[String], View[String]) in t { (view t.name, view t.note) }
fn parts(t: T) -> (View[String], String) in t {
  let (name, note) = both(t)
  (name, clone(note))
}
```
```hirsel
type T { name: String, note: String }
fn both(t: T) -> (View[String], View[String]) in t { (view t.name, view t.note) }
fn parts(t: T) -> (View[String], String) in t { both(t) }  // refused: OWN-8, both lends note
```

```hirsel
fn first(xs: List[String]) -> Option[View[String]] in xs { list.get(xs, 0) }
fn show(mut xs: List[String]) {
  if let Some(s) = first(xs) { let _ = string.byte_len(s) }
  list.clear(mut xs)
}
```
```hirsel
fn first(xs: List[String]) -> Option[View[String]] { list.get(xs, 0) }  // refused: OWN-20
```
```hirsel
fn grow(mut s: String) -> View[String] in s {
  string.push(mut s, "x")
  string.slice(s, 0, 1)
}
fn use_it(mut s: String) -> u64 {
  let v = grow(mut s)
  string.byte_len(v) + string.byte_len(s)             // reading s while v lives is accepted
}
```
```hirsel
fn last(mut xs: List[String]) -> Option[View[String]] in xs {
  let v = list.get(xs, 0)
  list.clear(mut xs)                                  // refused: OWN-10, v freezes xs
  v
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn grow(mut s: String) -> View[String] in s { string.slice(s, 0, 0) }
fn escape(mut src: Source) -> u64 {
  let v = match src { Text(mut s) => grow(mut s), Count(_) => return 0 }
  let n = string.byte_len(v)
  n
}
```
```hirsel
type Source = Text(String) | Count(u64)
fn grow(mut s: String) -> View[String] in s { string.slice(s, 0, 0) }
fn escape_then_retag(mut src: Source) -> u64 {
  let v = match src { Text(mut s) => grow(mut s), Count(_) => return 0 }
  src = Count(1)                                      // refused: OWN-10, v freezes src's payload
  string.byte_len(v)
}
```
```hirsel
fn grow(mut s: String) -> View[String] in s { string.slice(s, 0, 0) }
fn twice(mut s: String) -> u64 {
  let a = grow(mut s)
  let b = grow(mut s)                                 // refused: OWN-10, a freezes s
  string.byte_len(a) + string.byte_len(b)
}
```

### OWN-21: Scoped callbacks

A callable type written `scoped fn(..) -> U` is a **scoped callback**: it may capture views
and lend `mut` (LANG-14), and it is itself scoped (OWN-19). It may be bound by `let` and
passed on as an argument. Its view parameters last for one invocation, so neither `U` nor
any capture may be anchored to a parameter.

Every scoped callable value carries a static **capture descriptor**, computed once with the
closure body. It records each captured slot or formal anchor, its lexical scope
and its normalized read and write paths (OWN-17). The descriptor follows the value
through moves, scoped aggregates, argument substitution, returned anchors and joins,
where descriptors unite and a write covers reads of that place and its descendants. It is **activated** for a direct invocation,
for that invocation, and for a call that receives it as an argument, for that whole call,
except that a field callback of an `emit` literal is active only while its field is written
([MEM-4](memory.md#mem-4-sized-destinations)). At
activation each captured place must be live, and writable for a `mut` capture, and its loan
is checked as an argument of that call against the other arguments, active loans and
freezes (OWN-9 to OWN-12). Forwarding a received callback reborrows its loans and creates no
second loan of the same place; a received `scoped[view] fn` activates only view loans, and
forwarded as an unqualified `scoped fn` it reborrows the same view loans while its receiver
counts it as unknown ([LANG-13](language.md#lang-13-callables)). Each activation of a `mut` capture is a `mut` loan of the
captured slot, and a value installed through it, or into a place under it, may read only
that slot's written anchors (OWN-19), their parts and sub-views of them, as OWN-20 counts
them, and the regions its type names, as through a `mut` parameter (OWN-11); a captured
slot with no written anchor may so be given only a value that reads none. Anything else is
refused at the assignment, so the slot keeps its anchor set and capture descriptor across
every activation. A callback that lends a place `mut` therefore cannot be installed from
inside another closure into a slot anchored to that place, which is frozen (OWN-10); it is
installed in the outer body (`outer`). An inactive descriptor grants no access, and every captured
slot outlives the callback. A view of an owning callable used as a scoped callback freezes
that owner for the scoped value's extent. Every slot a body names is its function's own, its
parameters included (a slot is a local binding, a parameter or a statement temporary), so a
callback that captures never outlives the function that built it: a scoped callable that a
function returns, or installs through a `mut` parameter (OWN-11), captures nothing, or is
an argument, a part of one, or a call's result anchored to one (OWN-20), and keeps that
argument's descriptor through the returned anchor. Within a body, a capturing callback may
be stored in any slot its captured slots outlive, through a `mut` capture only as the
install rule above allows.

```hirsel
fn count_if(xs: List[String], keep: scoped fn(String) -> bool) -> u64 { 0 }
fn long_ones(xs: List[String], min: u64) -> u64 {
  count_if(xs, fn(s: String) -> bool { string.byte_len(s) >= min })
}
```
```hirsel
fn each(xs: List[String], f: scoped fn(String)) {}
fn grab(xs: List[String]) -> u64 {
  let mut last: Option[View[String]] = None
  each(xs, fn(s: String) { last = Some(view s) })     // refused: OWN-21, escapes the call
  0
}
```
```hirsel
fn zero(xs: List[u64]) -> (scoped fn() -> u64) in xs { fn() -> u64 { 0 } }
```
```hirsel
fn make(a: u64) -> (scoped fn() -> u64) in a { scoped fn() -> u64 { a } } // refused: OWN-21, a does not outlive the callback
```
```hirsel
fn read_in(m: List[u64]) -> u64 {
  let mut p: (scoped fn(u64) -> u64) in m = fn(x: u64) -> u64 { x }
  let change = scoped fn() { p = scoped fn(x: u64) -> u64 { list.len(m) + x } }
  change()
  p(1)
}
fn outer(take m: List[u64]) -> u64 {
  let mut p: scoped fn(u64) -> u64 = fn(x: u64) -> u64 { x }
  p = scoped fn(x: u64) -> u64 { let _ = list.push(mut m, x); x }
  p(1)
}
```
```hirsel
fn swap_in(n: List[u64], m: List[u64]) -> u64 {
  let mut p: (scoped fn(u64) -> u64) in n = scoped fn(x: u64) -> u64 { list.len(n) + x }
  let change = scoped fn() {
    p = scoped fn(x: u64) -> u64 { list.len(m) + x }    // refused: OWN-21, m is not an anchor of p
  }
  change()
  p(1)
}
```
```hirsel
fn inner(take m: List[u64]) -> u64 {
  let mut p: (scoped fn(u64) -> u64) in m = fn(x: u64) -> u64 { x }
  let change = scoped fn() { p = scoped fn(x: u64) -> u64 { let _ = list.push(mut m, x); x } }
  change()                                                // refused: OWN-10, m is frozen as p's anchor
  p(1)
}
```
```hirsel
fn direct(take src: String) {
  let cb = scoped fn() { let _ = string.push(mut src, "x") }
  let seen = view src
  cb()                                                    // refused: OWN-10, src is frozen
  let _ = string.byte_len(seen)
}
```

### OWN-22: Scoped types

`scoped type R { .. }` declares a record that may hold views. Its view fields are anchored
to the value's own anchor, written at uses as `R in p`; a declaration with several anchors
names them as parameters, `scoped type R[in a, in b] { x: View[A] in a, y: View[B] in b }`.
A scoped type is scoped (OWN-19); it may hold own fields, which make it move (OWN-3) and
are cleaned normally.

```hirsel
scoped type Cursor { input: View[Bytes], pos: u64 }
fn start(b: Bytes) -> Cursor in b { Cursor(input: view b, pos: 0) }
```
```hirsel
scoped type Cursor { input: View[Bytes], pos: u64 }
type Holder { c: Cursor }                                 // refused: OWN-19
```
```hirsel
scoped type Layer { under: Option[View[Layer]], n: u64 }  // refused: OWN-19, Layer is scoped
fn bump(mut l: Layer) { l.n = 1 }
```

### OWN-23: Generic bodies

A body is checked once with its type parameters rigid: it uses only what their declared
bounds give, so a call in it that asks a bound of `T` is refused unless `T` declares it. An
operation on a numeric parameter must type-check for every scalar its bound admits. Separate
parameters stay distinct even when one caller supplies the same type for both. A value of
type `T` moves in the body whatever `T` is later instantiated with: `let` moves it, and
`copy` needs `T: plain`. Instantiation never re-checks a body. A user-declared type
parameter cannot be instantiated with a scoped type (OWN-19).
A core operation may admit a scoped type argument when its parameters and result
keep that argument out of collections and nonstructural declared types.

```hirsel
fn id[T](take x: T) -> T { let y = x; y }
```
```hirsel
fn two[T](take x: T) -> (T, T) { (x, x) }                 // refused: OWN-5, x moved
```

### OWN-24: Conversions

The only conversions between kinds are:

| conversion | from | to | rule |
|---|---|---|---|
| `view p` | live place | scoped view | OWN-8 |
| `rc.new(take x)`, `arc.new(take x)` | own or plain, `shareable` | counted | [MEM-14](memory.md#mem-14-rc), MEM-15 |
| `rc.share(h)`, `arc.share(h)` | counted | another holder | MEM-16 |
| `rc.try_unwrap(take h)`, `arc.try_unwrap(take h)` | counted | own, if the count is 1 | MEM-16 |
| `rc.with_unique(mut h, f)`, `arc.with_unique(mut h, f)` | counted | the payload lent `mut` to `f`, if the count is 1 | MEM-15 |
| `clone(x)`, `clone_in(r, x)` | view of own, region or counted | own; for `clone_in`, region in `r` | [MEM-17](memory.md#mem-17-clone) |

There is no implicit counting, copy-on-write (std's `arc.update` is explicit), inferred
borrow or inferred uniqueness, and
no conversion from region data to own in place, from a resource to counted, or from scoped to
anything storable.

### OWN-25: Region values are read as views

A published region value is immutable for the life of its region and never moves
([MEM-5](memory.md#mem-5-publication)). It is read where a view of its type is expected,
with no `view` written, anchored to its region; a function taking `View[Text]` or an
unmarked `Text` parameter accepts it. `let` copies its locator, never its bytes.

```hirsel
fn width(t: Text) -> u64 { text.len(t) }
fn f(r: Region, s: Text in r) -> u64 { let u = s; width(u) + width(s) }
```

### OWN-26: The transition table

This table is the single authority for what each operation does to its inputs, its slots
and its limits, on success and on failure; other rules cite its rows. Notation: `L` live,
`M` moved, `?` maybe; `chg(n)` and `ref(n)` are admission and refund
([MEM-21](budgets.md#mem-21-admission), MEM-23); `F(x)` runs `x`'s finalizer and `Rel(x)`
releases its fields; `cause+=e` appends a cause ([FAIL-10](failure.md#fail-10-cause-chain));
"prop" is failure propagation. The last column names the one owner of every surviving value
after a failure ([FAIL-7](failure.md#fail-7-one-owner-per-survivor)).

**T1 Construction**

| row | operation | success | failure | owner after failure |
|---|---|---|---|---|
| T1.1 | `T(a: take a, b: e)` | fields evaluated left to right as written into temporaries, each stored as its field; value L, stored inline; nothing admitted | `e` fails | earlier temporaries dropped in reverse by statement cleanup; prop |
| T1.2 | a resource literal | as T1.1, then `chg` (commit) | `e` fails; `chg` refused | `e`: as T1.1. Refused: nothing admitted, cleaned or run; the value `Error((c, F))` owns `F`: its one field, or the tuple of all its fields in declaration order; with no fields, `Error(c)` |
| T1.2a | an owning closure | as T1.1, then `chg` (commit), then captures moved into the environment | `e` fails; `chg` refused | `e`: as T1.1. Refused: failure `Capacity` before any capture moves; the captures stay in their slots for the cleanup; prop |
| T1.3 | `box.new(take x)`, `rc.new(take x)` | `chg` (commit), then `x` moved into the new node, count 1 for `rc`; no block `x` owns is freed | `chg` refused: failure `Capacity` | `x` a statement temporary, dropped by the cleanup; prop |
| T1.4 | `arc.new(take x)` | as T1.3; a recorded event ([CONC-10](tasks.md#conc-10-event-order)) | as T1.3, recorded | as T1.3 |
| T1.5 | `clone(x)`, `clone_in(r, x)` | copy L; `chg` per new block; `share` per counted edge | `chg` refused at block k: failure `Capacity` | own blocks copied so far dropped and shares released in reverse, each `ref`, before the failure is raised; region bytes stay charged until close; `x` untouched; prop |
| T1.6 | `span.push(mut b, x)` | value moved into the builder | `chg` refused: failure `Capacity` | the value a statement temporary, dropped by the cleanup; the builder unchanged; region bytes stay charged; prop |
| T1.7 | `finish(take b)` | region value L | cannot fail | |
| T1.8 | `build_in`, `build_stream_in` | width check, then `chg(n)` (commit), then the writer runs once | `Error(Overflow())` or failure `Capacity` before the writer runs; the writer's `Error` | nothing allocated before commit; after it the `n` bytes stay charged until close and nothing is published |
| T1.9 | `finish_trim(take b)` | region value L; `ref(round8(n) − round8(used))` at the allocation's record | cannot fail | |
| T1.10 | `seq.index_in(r, s)` | `chg` (commit), then the table | failure `Capacity` | nothing allocated; the source unchanged; prop |
| T1.11 | ordered structural construction | typed locals in declaration order, then one T1.1 constructor or owner conversion | evaluation stops or validation fails | cleanup drops each initialized local still owned by the scope exactly once |
| T1.12 | keyed structural construction | one `Option` per field of the chosen case, then T1.11 on completion | duplicate leaves the slot untouched, missing field or validation error gives `None` | each filled slot or moved temporary has one owner until moved or dropped |

No result exists before completion. Slot payloads, occupancy tags, temporaries
and cleanup flags count toward ordinary frame storage. The usual stack limits,
`noalloc`, `bound` and budget rules apply to every expression and owner call.
A return, `?` or failure including `Capacity` runs the existing scope cleanup.
Empty slots have no payload to drop.

**T2 Bindings and views**

| row | operation | success | failure | owner after failure |
|---|---|---|---|---|
| T2.1 | `let y = x`, `x` moves | `y` L, `x` M | | |
| T2.2 | `let y = x`, `x` copyable | both L | | |
| T2.3 | `take x` argument | `x` M; a caller temporary until entry | callee fails | before entry the caller's cleanup, after it the callee's |
| T2.4 | `let v = view p` | `p` frozen through the last reachable observation of this view (OWN-10) | | |
| T2.5 | `mut x` argument | `x` L with the last installed value; if the result is anchored to `x` (OWN-20), `x` frozen for the result's extent | callee fails | `x` L with the last installed value; no freeze; the caller's cleanup; a pending result dropped by a failing cleanup is T6.3 |
| T2.6 | exit edge | views end, then owners are cleaned | | |

**T3 Assignment and destructure**

| row | operation | success | failure | owner after failure |
|---|---|---|---|---|
| T3.1 | `q = e`: resolve `q` (reserved), evaluate `e` | install | `e` or an index fails | `q` unchanged (OWN-12); moves made by `e` stand; prop |
| T3.2 | install, `q` L | install `v`; `F(old)`, `Rel(old)` | `F(old)` fails | `q` owns `v`; old's fields released; `cause+=e`; prop |
| T3.3 | install, `q` ?, flag set | as T3.2 | as T3.2 | as T3.2 |
| T3.4 | install, `q` ? with flag clear, M or uninit | install `v`; set the flag if flagged | | |
| T3.5 | `replace(mut q, take v)` | install `v`; result owns old, unfinalized | | |
| T3.6 | discarded `replace` result | dropped at statement end | its finalizer fails | `q` owns `v`; `cause+=e`; prop |
| T3.7 | whole destructure | `r` M; bound fields L; omitted fields dropped in declaration order; a resource's whole block `ref`: its field storage, unused cause cell and unused grant; blocks the fields own stay with them | an omitted drop fails | `cause+=e`; next omitted drop; prop cleans bound fields |

**T4 Counted values**

| row | operation | success | failure | owner after failure |
|---|---|---|---|---|
| T4.1 | `share(h)` | count + 1 | cannot fail | |
| T4.2 | holder drop, count > 1 | count − 1 (Arc: recorded) | cannot fail | |
| T4.3 | holder drop, count = 1 | payload released by worklist; each node `ref` (Arc: one recorded event) | cannot fail | |
| T4.4 | `try_unwrap(take h)` | count = 1: payload L, the node alone `ref`; Arc: recorded | count > 1 | the error owns `h`; count unchanged |
| T4.5 | `rc.with_unique(mut h, f)`, `arc.with_unique(mut h, f)` | count = 1, Arc recorded: payload lent `mut` to `f`, result `Some(r)`; count unchanged | count > 1, Arc recorded: `None`, `f` not run; a failure in `f` | `h` keeps its holder; after a failure the payload holds what `f` installed; prop |

**T5 Regions and limits**

| row | operation | success | failure | owner after failure |
|---|---|---|---|---|
| T5.1 | `region r { .. }` enter | `r` open | cannot fail | |
| T5.2 | region allocation of n bytes | `chg(n)` | failure `Capacity` before any write | nothing allocated; earlier bytes stay charged; prop |
| T5.3 | region close, any exit edge | views end; owners drop; all bytes `ref` | cannot fail | |
| T5.4 | `bound bytes n { .. }` enter | `chg(n)` to the current limit; a new limit of n is current | `chg` refused: the body does not run | the value `Error(c)`; nothing moved |
| T5.5 | bound exit, any edge | views end; owners drop; the unused part `ref`; surviving blocks handed to the parent ([MEM-20](budgets.md#mem-20-limit-records-and-hand-over)) | cannot fail | |
| T5.6 | admission of n | used + n ≤ size: used += n | refused, with `Capacity(requested: n, available: size − used)`; an event ([MEM-20](budgets.md#mem-20-limit-records-and-hand-over)) | per the operation's row: the failure `Capacity`, or the value `Error` of T1.2, T5.4, T7.1a, T7.5b and the `try_` operations |
| T5.7 | refund of n | used −= n at the block's limit | cannot fail | |
| T5.8 | `bound steps n { .. }` enter | n reserved from the current step bound, if any; a new step bound of n is current ([MEM-30](budgets.md#mem-30-step-bounds)) | n exceeds what is left: the body does not run | `Error(OutOfTime)`; nothing moved |
| T5.8a | `bound steps <= n { .. }` enter | the current step bound reserves up to n steps; the reservation sets the new bound. With no current bound, the new bound is n | cannot fail | |
| T5.9 | a step | one step of the current step bound used | past the bound: failure `OutOfTime` at the step | per FAIL-7 |
| T5.10 | step-bound exit, any edge | views end; owners drop; the unused steps return to the enclosing bound, once no task spawned under the bound runs; a failure whose causes are all this bound's `OutOfTime` becomes `Error(OutOfTime)` | cannot fail | |

**T6 Resources and cleanup**

| row | operation | success | failure | owner after failure |
|---|---|---|---|---|
| T6.1 | `close(take f)` and other consuming APIs | `f` M | per signature | the error owns what its type lists |
| T6.2 | implicit drop | `F(f)`, `Rel(f)`, `ref` | `F` fails | `cause+=e`; remaining drops continue; prop |
| T6.3 | exit edge with a pending value | drops, then the value is delivered | drop k fails | `cause+=e`; the pending value is dropped at once; remaining drops; prop past the target |
| T6.4 | cancellation observed | failure with cause `Cancelled` | | as any failure |

**T7 Tasks**

| row | operation | success | failure | owner after failure |
|---|---|---|---|---|
| T7.1 | `task.spawn(.., inputs…, f)` | `chg` (commit); the child owns the [input payload](tasks.md#conc-3-spawn) `x` | `chg` refused: failure `Capacity` | `x` a statement temporary, dropped by the cleanup; prop |
| T7.1a | `task.try_spawn(.., inputs…, f)` | as T7.1 | `chg` refused | the value `Error((c, x))` owns `x` |
| T7.2 | `send(tx, take x)` | recorded publication (commit); the queue owns `x` | `Closed` | the error owns `x` |
| T7.3 | cancelled before publication | | `Cancelled` | the sender's cleanup drops `x` |
| T7.4 | `receive(rx)` | the receiver owns the item | `Closed` | |
| T7.5 | `join(take h)` | `Ok(r)`: the joiner owns `r` | `Failed(causes)` or `Cancelled(causes)` | the joiner owns the cause chain |
| T7.5a | `try_join(take h)` | child ended: as T7.5, inside `Ok` | child running | the value `Error(h)` owns `h` |
| T7.5b | `task.widen(mut h, bytes n)`, `task.give_back(bytes n)` | `n` moves between two limits ([MEM-19](budgets.md#mem-19-limits)); no value moves | refused | the value `Error(c)`; both limits as they were |
| T7.6 | handle dropped unjoined | child cancelled; shielded wait; its result or chain dropped | | recorded |
| T7.7 | queue dropped with items | items dropped, last published first | an item's finalizer fails | `cause+=e`; continue |

Every refusal in this chapter is made when the definition is checked; nothing refused
runs.
