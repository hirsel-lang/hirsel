# Language

### LANG-6: Evaluation order

Evaluation is strictly left to right: a call's arguments, then the call; a construction's
operands as written, whatever their fields' declaration order; an operator's operands; an assignment's place, then its value
([OWN-12](ownership.md#own-12-assignment)). `&&` and `||` skip their right operand when the
left decides, and `a ?? b` runs `b` only when `a` has no payload; `??` orders and ends its
temporaries as the `match` it stands for ([LANG-18](#lang-18-errors)). A temporary lives to the end of its statement; in the condition of an `if` or
`while`, it ends when the condition has been evaluated, before a branch or the loop body
runs, except that one an `if let` or `while let` binding reaches lives as long as that
binding ([OWN-8](ownership.md#own-8-views)), or as long as the value of an `if let` branch when
that value reaches it, and a pattern that does not match, in a
`let .. else` too, releases the value it was matched against and that value's temporaries
before the `else` branch runs or the loop exits; in an operand of `&&` or `||`, it ends when that operand's `bool` has been produced; in
a match arm's expression, it ends when the arm's value has been produced, before the match's
own cleanup, unless the arm's value reaches it, and then it lives as long as the match's
value; a `match` scrutinee that no arm takes, and its temporaries, follow the expression the
match is in, so they live across every arm, though an ordinary view freezes its anchors
through its last reachable use (OWN-8). In a block's tail, a function
body's included, it lives to that block's exit and ends before the block's locals are
cleaned, unless the block's value reaches it; a temporary that a `let` binding's value, or
a block's value, reaches lives as long as that value. A moved argument stays a
caller-owned temporary until the callee is entered
([FAIL-3](failure.md#fail-3-commit-points)).

```hirsel
fn f(d: Dir) -> Result[(HostFile, HostFile), IoError] {
  Ok((host.open(d, "a", Read)?, host.open(d, "b", Read)?))   // a is opened first
}
```
```hirsel
type T { name: String }
fn keep(take t: T) -> bool { let T(name: _) = take t; true }
fn f(take a: T) -> bool { a.name == "x" && keep(take a) }   // a.name's view ends at ==
```
```hirsel
type P { name: String, n: u64 }
fn made() -> P { P(name: "p", n: 1) }
fn g(n: u64) -> u64 { n }
fn f() -> u64 { g(match made() { p => p.n }) }   // made's result is released after g returns
```
```hirsel
fn copy_len(s: String) -> u64 {
  if let Ok(t) = string.from_utf8(string.into_bytes(string.from(s))) { string.byte_len(t) } else { 0 }   // the copy lives in the branch
}
```

### LANG-7: Names

`bytes` and `region` follow the same [keyword rule](syntax.md#lang-2-keywords) as
other reserved words. Both may name record fields and labelled variant payloads.
They are reserved as binding and parameter names, including in closures with
inferred parameter types and after a parameter mode. LANG-2 reports the reserved
word at its token when it appears in a parameter name position in
[LANG-5](syntax.md#lang-5-grammar).

Record part names are distinct within their record. A part may share a field's name
only when that field alone is its complete definition, as in `data = data` or
`data = {data}`. Declaring a part gives no permission to project its members as
values. [OWN-9](ownership.md#own-9-overlap) defines their expansion.

A generic function's body resolves its names where it is declared, whether or not anything
instantiates it. A name that depends on a type parameter, such as a field of a `T` value,
is resolved at each instance.

Qualified lookup uses PROG-2 visibility. A merged core module admits a package-visible
extension only for readers in its defining package, before deciding ambiguity. A contextual
variant must be visible to the reader even when the expected type selects it.

There are no imports. Types and values have separate namespaces, and the grammar decides
which one a name is read in: a name in a type position (LANG-5) is a type, and any other
name is a value. A type name resolves, in order, to a builtin type name (LANG-10), a type
of the current module or a type of the **prelude**, and declaring a type or a
type parameter with a builtin type name is refused; a bare value name, with no dot, resolves to a local, a function or constant of the current
module, a function of the prelude, a module of the current package, a dependency package or
a core module. The prelude is the `core` module of the core library: every `pub`
declaration in `core/core/core.hirsel` ([core](core.md)), and nothing else. The head `a`
of a dotted path `a.b` resolves in this order: a local or parameter in scope, then a module
of the current package, a dependency package or a core module, then a constant of the
current module, and nothing else. If `a` is a local or a constant, `.b` selects a field of
its value; if a module or package, `.b` selects a member, so another module's constant is
read as `m.ORIGIN.x`. A module wins over a constant of its name. A function is never the
head of a path: a head that names only a function, or nothing, is refused here, at the
head, and is never rebound. If a local module shadows a dependency alias and the qualified
lookup fails, the diagnostic marks the path head and names the shadowing. Choose another
dependency alias to refer to that package. Lookups that find a member of the local module
continue to use it.

A package's **root module** is its module whose path is the last component of the
package's name: module `store` of package `store`, module `json` of package `b.test/json`,
module `core` of the core library. A dependency's alias (packages.md section 1), and a
package's own last name component inside it, is the head of a path into that package, and
`.b` after it selects a member of its root module or a module of the package, so
`bjson.version()` calls the root module `json` of the package an alias `bjson` binds: `store.fetch(..)` calls the root module's `fetch`, `store.Tx` names its type, and
`store.wal.append(..)` calls a member of module `wal`. The root module is reached only that
way, so `store.store.fetch` names nothing and is refused here, at the second `store`. Inside
the package the head `store` is the root module itself, as a module of the current package,
so the same path reads the same member there. A root module member that has the name of a
module of its package is refused here, at that member, with the module as the causal site,
so `.b` after a package name is never ambiguous. A package with no root module, as `std`,
is reached only through its modules (`std.order.compare`). So a module may
define a function with the name of a module, as an entry point `main` beside a module
`main`, and in it `main.main(..)` calls the module's `main`. In a type position the last
name of a path is a type (`path.Path`). A path in a type position resolves only through
modules, dependency packages and types; a value local, parameter or constant never takes
part. So `fn f(c: char)` names the builtin type and `char.digit(c)` a module
member.

A package module may have the name of a core module; it then **extends** it. In a module of
package P, the name of a core module `m` reads one merged set: the core members of `m`, and
the `pub` members of every module named `m` in P and in P's dependencies, and the `pkg`
members of P's module (with the private
members of the module itself, when it is one of them). A member that has the name of a core
member is refused, so an extension never redeclares or shadows one; two extensions that
declare one name are refused where that name is read through `m`. Each member keeps its
definition identity (package, module path, name): `list.push` is the core library's and
`list.sort` the standard library's, and visibility and type identity read that identity.
An extension sees no private member of the core module. A fresh local or parameter may hide
a local, parameter, module, dependency, module value or prelude function. A `let`'s type,
initializer and failure `else` see the old bindings. After success the new binding wins,
even later in the same block. A match scrutinee or `for` iterable is outside its pattern;
the successful guard and body are inside. Leaving the scope restores the previous binding.
A local at the head of a dotted value path selects a field; lookup never retries a hidden module.
Names bound together by one pattern or header must be distinct, including region formals
and value parameters of one header. `_` binds no lookup name. `main`'s argument list is written `argv: Args` in this
specification; `args: Args` is equally legal. Two definitions with one name in one module are refused. Each attribute kind occurs at
most once on a declaration; a second occurrence is refused under LANG-7 at that attribute,
with the first occurrence as the causal site. Live fields of a record have distinct names; a
duplicate is refused under LANG-7 at the later field, with the first occurrence as the
causal site. Live variants of a variant type have distinct names; a duplicate is refused
under LANG-7 at the later variant, with the first occurrence as the causal site.

A bare variant is written `Ok(x)` or `None`. Where a bare constructor or pattern has an expected
type ([LANG-11](#lang-11-typing-is-local); a pattern's is its scrutinee's), the variant is
selected from that type, whichever module, package or core module declares it, when the type
is visible there and not opaque ([PROG-2](programs.md#prog-2-visibility)). With no expected
type, or one that is still a hole, a bare value name that names no local, function or
constant resolves as a bare type name does: in the current module, then in the
prelude, and nowhere else. The current module includes its private types; a sibling module, a
dependency and a core module other than the prelude are outside, and an opaque type supplies
no constructor outside its module. At the first of those two levels that has a constructor of
that name, it is the record type of that name if that level declares one, and otherwise the
variant of the one type there that declares it. Where two or more types at that level declare
it, it is the variant of the one that alone declares it with as many payloads as the
constructor writes, so `Ok(x)` is `Result`'s and a bare `Ok` is `Push`'s; with none or several
such, the constructor is refused here, even when the other level has one too. A name neither level
has is refused here, and when a visible type elsewhere declares the variant the refusal names
that type's path and the fix, an expected type written with it, as `let j: work.Job = Done`
or `(Done : work.Job)`. So a variant added to core or a dependency never takes over or refuses
a constructor the current module declares, and a bare variant without an expected type reads
exactly as a bare type name does (the order at the start of this rule).

A module-qualified variant such as `work.Done` is available in both an expression and a
pattern. The qualifier resolves as for a type or function in that module. The expected
type selects a visible variant declared in the named module. Without an expected type,
the module and the number of payloads must identify one visible variant. Only modules
and dependency packages qualify variants. Core roles (`Result`, `Capacity`, the
capability types) are fixed by definition path.

```hirsel
fn digits(s: String) -> Result[u64, ParseError] { int.parse(s) }
fn list(xs: List[u64]) -> u64 { list.len(xs) }            // list.len is the core module's
```
```hirsel
type Point { x: i64, y: i64 }
const ORIGIN: Point = Point(x: 0, y: 0)
fn left() -> i64 { ORIGIN.x }
```
```hirsel
// in a package that depends on package store, whose root module is store/store.hirsel
fn lookup(tx: store.Tx, t: store.Table[u64, u64]) -> Result[Option[u64], store.Error] {
  store.fetch(tx, t, 1u64)
}
```
```hirsel
fn stutter(db: store.store.Db) -> u64 { 0 }               // refused: LANG-7, at the second store
```
```hirsel
fn width() -> u64 { 8 }
fn f() -> u64 { width.bits }                              // refused: LANG-7, width is a function
```
```hirsel
fn pick[T](take x: T) -> T {
  no_such_name(take x)                                    // refused: LANG-7, nothing instantiates pick
}
```
```hirsel
fn f(x: u64) -> u64 { let x = x + 1; x }                  // f(4) is 5; the initializer reads the parameter
```
```hirsel
type Job = Done | Running
fn local() -> Job { let j = Done; j }                     // Job's: the module comes first
fn reply() -> DirReply { let r: DirReply = Done; r }      // selected by the expected type
fn ended(r: DirReply) -> bool { if let Done = r { true } else { false } }
```
```hirsel
fn f() -> u64 { let _ = Done; 0 }                         // refused: LANG-7, several prelude types declare Done
```
```hirsel
fn f() -> u64 { let _ = NotUtf8; 0 }                      // refused: LANG-7, env.EnvError is not in scope
fn g() -> env.EnvError { let e: env.EnvError = NotUtf8; e } // the fix: an expected type
```

### LANG-8: Signatures

Every top-level function writes its parameter names, modes and types,
the result type and its anchors ([OWN-20](ownership.md#own-20-scoped-results-name-their-anchor)),
any effect bounds and region outlives clauses ([MEM-6](memory.md#mem-6-roots)). Checking a body
uses the signatures, borrow summaries and [type summaries](ownership.md#own-2-type-summaries)
it names.

For a `pub fn`, an unrefined borrowed parameter permits a whole read or, for `mut`, a
whole write. A bare result anchor `in r` covers the whole argument. The same promises
apply to callers in the defining unit. A written refinement such as
`mut r: Reader {data, mut cursor}` or a dotted result anchor such as `in r.data`
sets a checked upper bound at every visibility, including on an uninstantiated generic.

For direct calls to `fn` and `pkg fn` without these bounds, infer the field reads and
exclusive writes of each borrowed record parameter and the result paths within each
written root. Include calls through helpers, captures, branches, error exits and cleanup.
Resolve mutually recursive functions together until their summaries stabilize. Preserve
arbitrary finite inline nesting. Widen only a path that grows through recursion or loses
a known projection, using a containing prefix. An uncertain origin within a written
root uses that whole root. A function with inferred access can still be used as a
function value. Calls through a callable type, closures, foreign calls and unknown
callees use whole access at each actual argument. A body edit that changes an inferred
summary can change whether a caller checks.

The transform-fragment check for a `StaticFn` given to `flow.stage`
([CONC-14](tasks.md#conc-14-flows)) also reads each body in the instance set
[PROG-9](programs.md#prog-9-code-descriptors) defines. Editing a dependency's body
can therefore refuse that call.
A closure writes its parameter names and modes. It writes every parameter type, or none
of them when its expected type gives them ([LANG-11](#lang-11-typing-is-local)); its
result type may be omitted when the expected type gives it.

**Suspension.** The checker infers whether a function or closure may wait from its calls and
cleanup, including in public functions and generic instances.
A direct call inherits the callee's effect through helpers and mutually recursive
calls. The entry `main` and ordinary tests may wait by default. Constructing or
passing a closure does not invoke it. Waiting operations may observe cancellation
([CONC-7](tasks.md#conc-7-cancellation-points)). Entering a user function that can
wait adds no cancellation point.

A callable type such as `fn(Clock)` accepts both waiting and non-waiting functions.
An invocation of an unknown callback may wait. When the callback is known, use its
effect at that call. An immutable local keeps its initializer's known non-waiting
effect even under a wider callable annotation. A mutable slot uses its declared
bound. A `take` parameter keeps the known effect unless the body assigns to it or
lends it with `mut`. A mutable loan must preserve the callback's guarantees because
the callee may replace it. When a helper passes a callback on, the effect depends
on whether and how the callee invokes it.

Write `nowait` after the result, or after the parameters for an omitted result, to
require that neither calls nor cleanup can wait. The checker refuses a body that breaks this
bound. For a named function it reports `LANG-8` at the function name and shows a
shortest path to a waiting operation. The path names calls, callback invocations
and cleanup that may wait. A `nowait` callable type admits only non-waiting callbacks
([LANG-13](#lang-13-callables)). On a bodiless core or
[foreign declaration](foreign.md#ffi-2-foreign-modules), the call may wait unless
the declaration promises `nowait`. The provider must uphold that promise.

An effect bound follows the innermost open callable header. In `fn() -> fn() nowait`,
the returned callback cannot wait. In `fn() -> (fn()) nowait`, the call that returns
the callback cannot wait. The same grouping applies to `noalloc` and `nofail`.

A function may wait if it releases a resource whose finalizer can wait, including
through a helper or a nested field. Abandoning a task handle or task set may also
wait. This applies to explicit drops, replacement of an owned value and cleanup
on scope exits. Borrowing a value or moving it on to another owner does not run
its cleanup. A finalizer that cannot wait adds no suspension effect.

Cleanup still runs shielded and observes no cancellation
([FAIL-11](failure.md#fail-11-resources), [CONC-8](tasks.md#conc-8-abandoned-handles)).
A flow transform's reach holds no resource, so its implicit cleanup runs no user code.

`noalloc` after a header, after `nowait` when both are written, promises that a call admits
nothing ([MEM-21](budgets.md#mem-21-admission)) on any path, including failure and the
cleanup of every value the call drops. It is part of the callable type (LANG-13). The promise
is checked from signatures and the core operations below. It is never inferred for a
function: a bodiless core function's `noalloc` is as written, and a foreign function's signature is outside the checker,
so one written `noalloc` is refused here. In a `noalloc` body each of these is refused here,
at the operation:

- a call of a function, or an invocation of a callable, whose type is not `noalloc`;
  `isolate`, every foreign function and every growing function are such calls. Direct
  calls of `list.clear` and `list.truncate` are allowed when their element type is
  `noalloc_drop`. A direct call of `list.sort_ordered` is allowed for a concrete fixed-width
  integer element type, which selects the radix sort;
- `bound bytes` (`bound steps` is allowed);
- the creation of an owning closure, a resource, a task, a channel, a counted or boxed
  value or a region, and every other operation that
  [MEM-24](budgets.md#mem-24-logical-charges) charges, a byte-string literal used as an
  owned `Bytes` included (a `String` or `FrozenBytes` literal, and a read of a static
  computed constant, charges nothing and is allowed);
- `clone` of a value that is not `plain`;
- a `?` or `?=>` that copies what its operand keeps ([LANG-18](#lang-18-errors));
- the drop of a value whose type is not `noalloc_drop`
  ([OWN-4](ownership.md#own-4-bounds)).

Growth is an admission ([MEM-26](budgets.md#mem-26-growth-charges-the-current-limit)), so a
function that may grow a parameter is not `noalloc`, whatever its caller reserved; no signature states "admits only by
growing `out`". A function has one form: it either grows and is unmarked, or is `noalloc` and
never grows, and then reports "does not fit" as a value of its own error type, never as
`Capacity`.

A closure may write `noalloc` after its header and is then checked like a function. One
that does not write it is `noalloc` exactly when a `noalloc` callable type is expected of it
and its body passes that check; a body that does not is refused here, at the closure, naming
the operation. A finalizer writes the word after its parameter, `drop(r) noalloc { .. }`
([MEM-27](budgets.md#mem-27-finalizer-grants)). When a refused call names a function of the
same package, the report also names the chain of calls from it to an operation that may
allocate; the chain is diagnostic only and never changes what is accepted.

`nofail` stands in the place of `noalloc` and implies it. It promises that a call cannot fail
on any path, and it is part of the callable type (LANG-13). The promise is checked like
`noalloc`, from signatures and the body's own text: no value, range or proof makes an operation
acceptable, so `xs[0]` and `1 + 2` are refused too. In a `nofail` body each of these is refused
here, at the operation, besides everything a `noalloc` body refuses:

- `+`, `-`, `*`, `/`, `%`, `<<` and `>>` on integers, integer negation, indexing, slicing, and
  every core operation that can fail with `Overflow`, `Division` or `Bounds`, such as
  `int.narrow` and `list.set`. The wrapping, saturating, checked and `Option`-returning forms
  are allowed;
- `fail`, `assert`, `option.unwrap`, `result.unwrap`, re-raising a cause, and `isolate`;
- `while` and `loop`. `for` is allowed;
- a call of a function, or an invocation of a callable, whose type is not `nofail`. The direct
  calls of `list.clear` and `list.truncate` that `noalloc` allows are allowed here too;
- recursion, directly or through other functions, whether the body calls or only names them.

`list.get_mut` changes a list element in such a body
([core library](core.md#contracts-the-signatures-do-not-state)). A `nofail` function that can wait may
still end early when a wait observes cancellation. A closure takes the mark as it takes
`noalloc`: written after its header, or because a `nofail` callable type is expected of it. One
written `noalloc` is not `nofail`.

```hirsel
fn release(mut held: List[u64], i: u64) nofail {
    let _ = list.get_mut(mut held, i, scoped fn(mut n) { n = int.saturating_sub(n, 1) })
}
```

A body that does not have its declared result type is refused by LANG-11, at the
expression that has the wrong type.

`cold` before `fn` declares a cold function: one the author expects to run rarely, such
as a slow path or a failure report. It changes no result, charge or failure, and it is not
part of the callable type, so a cold function's value fits the same callable types as an
ordinary one. An engine never inlines a cold function, weights each branch whose arm calls it
directly as unlikely, and places its body with the failure paths; an engine may ignore all
three. `cold` stands only before `fn` in a function item, after any `pub` or `pkg`
([LANG-5](syntax.md#lang-5-grammar)): a type, constant, closure, finalizer or clone body
cannot be cold. Core and std mark their own slow paths the same way.

```hirsel
fn pause(c: Clock, deadline: u64) { host.sleep_until(c, deadline) }
fn later(c: Clock) { pause(c, 1000) }
fn stamp(c: Clock) -> u64 nowait noalloc { host.mono_ns(c) }
```
```hirsel
fn pause(c: Clock) nowait { host.sleep_until(c, 0) }  // refused: LANG-8, pause can wait
```
```hirsel
fn sum(xs: List[u64]) -> u64 noalloc {
    let mut s: u64 = 0
    for x in xs { s += x }
    s
}
fn run(f: scoped fn() noalloc) noalloc { f() }
fn quiet() { run(fn() {}) }
```
```hirsel
fn bad(mut xs: List[u64]) noalloc { list.push(mut xs, 1) }   // refused: LANG-8, list.push may allocate
```
```hirsel
fn run(f: scoped fn() noalloc) noalloc { f() }
fn g() { run(fn() { let b: Box[u64] = box.new(1) }) }     // refused: LANG-8, the closure allocates
```
```hirsel
cold fn report(x: u64) -> u64 { x + 1 }
fn step(x: u64) -> u64 { if x > 1000 { report(x) } else { x } }
```

The modifier `secret` is contextual immediately before `fn`. It remains an ordinary
identifier elsewhere, including in `secret.share(s)`. A `secret fn` computes on
the bytes of the secrets that it takes ([SECRET-2](secret.md#secret-2-protected-invocation)).
Its declaration grants no rights. A byte designation
has type `Secret[Bytes]`. A designation for a closed record `Pair` of
fixed-width fields has type `Secret[Pair]`. Both types are opaque. Passing, moving,
borrowing or sharing a designation preserves its payload type. A bare
`Secret` in type position is an arity error. The grant kind remains `Secret`.

### LANG-9: Nominal types

A type definition declares a record (`type P { x: i64, y: i64 }`), a variant type
(`type Shape = Circle(f64) | Rect(w: f64, h: f64)`, a single variant `Only()`) or a
transparent alias (`type Ids = List[u64]`), as LANG-5 tells them apart. An alias is its
right-hand side; a chain of aliases that reaches itself is refused, at the reference that
continues the chain in the member whose definition identity is least, as
[OWN-2](ownership.md#own-2-type-summaries) reports a cycle. A variant
needs its parentheses: `type Unit = Unit` has a type on its right, so it is an alias of
itself and refused by that rule, and a one-variant type named like its variant is
`type Unit = Unit()`. Payloads are all
labelled or all positional. A record is constructed with every live field labelled
exactly once, in any order, `P(x: 1, y: 2)` or `P(y: 2, x: 1)`, a field with a default
([SEM-10](semantics.md#sem-10-codecs)) included; a variant with labels exactly when its payloads are
labelled; labels appear in no other call. A label selects a field, not a position: the
operands are evaluated in written order ([LANG-6](#lang-6-evaluation-order)) and each is
stored as its field, so the value, its layout, its codec bytes and its drop order are those
of the declaration whatever order is written. A labelled argument whose expression is a local of
the same name may be written as that name alone, **punned**: in a call of a record or of a
labelled variant, a bare name `x` is `x: x`, so with locals `x` and `y`, `Point(x, y)` is
`Point(x: x, y: y)` and `Point(y, x: 0)` mixes the two. A labelled construction is refused
here, before any operand runs, at its first label that names no live field (a removed field
included), at the second label of a field, or at an unlabelled argument that is not a pun,
`Point(x + 1, y)`; otherwise, at its `)`, when a field is missing. A positional payload is
never punned and keeps its count and order. Patterns pun the same way ([LANG-17](#lang-17-match)). The representation keyword (`resource`,
`scoped`), the `@compact` attribute, or their absence is fixed by the definition
([OWN-1](ownership.md#own-1-representation-is-declared-once)). A nominal type's identity is
its definition path; two definitions with equal fields are different types.

```hirsel
type Shape = Circle(f64) | Rect(w: f64, h: f64)
```
```hirsel
type Bad = A(x: u64, u64)                                 // refused: LANG-9, mixed payload labels
```
```hirsel
pub type OutOfScope = OutOfScope                          // refused: LANG-9, an alias of itself
```
```hirsel
type Point { x: i64, y: i64 }
fn up(x: i64, y: i64) -> Point { Point(x, y: y + 1) }
```
```hirsel
type Point { x: i64, y: i64 }
fn up(x: i64, y: i64) -> Point { Point(x, y + 1) }      // refused: LANG-9, y + 1 is not a pun
```
```hirsel
type Point { x: i64, y: i64 }
fn flip(x: i64, y: i64) -> Point { Point(y: x, x: y) }
```
```hirsel
type Point { x: i64, y: i64 }
fn twice(x: i64) -> Point { Point(x, x: 0) }             // refused: LANG-9, x is labelled twice
```

### LANG-10: Built-in types

The builtin type names are `bool`, `char`, `i8` to `i64`, `u8` to `u64`, `f8e4m3`, `f8e5m2`, `bf16`, `f16`, `f32`, `f64`,
`Inline` ([SEM-9](semantics.md#sem-9-inline-arrays)) and `Simd` ([SEM-11](semantics.md#sem-11-vectors)); unit `()` and tuples `(A, B, ..)` are
written by syntax. Every other type a program names
without declaring it is declared in the prelude ([core](core.md)), `Option`, `Result`,
`String`, `List` and the capability types included. `Never` is the type of `return`,
`break`, `continue`, `fail` and a loop with no `break`, and converts to every type. Kinds
are in [OWN-3](ownership.md#own-3-kinds).

### LANG-11: Typing is local

Each expression is checked in its own body against an expected type where one is
available. A call must supply one argument for each parameter. All occurrences of a
type parameter in that call must agree.

A cooked string with fields synthesizes `String`. Each field expression synthesizes its
own type. The specification, other fields and the expected type of the whole string
supply no expected type to a field. Thus `"\(7)"` is refused at `7`, while `"\(7u8)"`
and `"\((7 : u16):04x)"` are accepted. SEM-3 gives the closed rendering set.
An integer or float parameter admits a spec only if every type allowed by its bound
admits it. No user definition participates in selecting the renderer.

Types are checked bidirectionally within one body: an expression is checked against an
expected type where one exists, and its type is synthesised otherwise. These are the
**sources of an expected type**, and nothing else is one. A sibling argument can
constrain the parameter type through the signature of the same call, as described below.
A sibling branch or arm can fix a type parameter of the same `if` or `match`, as
described below.

- a `let` with a written type: its initializer;
- an ascription `(e : T)` ([LANG-5](syntax.md#lang-5-grammar)): `e`;
- a call's parameter types and a constructor's declared field types, with type
  arguments filled in as described below: each argument or field;
- the declared type of the place `q` in `q = e` ([OWN-12](ownership.md#own-12-assignment)):
  `e`; a compound assignment `q op= e` types as `q op e`;
- the function's declared result type: each `return e` and the body's tail; a closure's
  result type, written or expected: its body's tail;
- a closure's expected callable type ([LANG-13](#lang-13-callables)): the types of
  parameters the closure writes without one;
- the expected type of a block: its last expression; of an `if` or `match`: each branch or
  arm; of a loop: each `break` value;
- with none of those, what the earlier branches, arms or `break` values whose type is not
  `Never` have fixed, in source order: every later one, so `if c { Some(1u64) } else { None }`
  types; the branches of one `if` and the arms of one `match` are **joined**, as stated below;
- binary operands take the operator's expected result type where it determines their
  type. A generic call result on the left that its parameters leave open can take its
  type from a right operand with a fixed type. A literal operand takes the type of the
  other operand ([LANG-21](#lang-21-operators)). The expected type of a unary `-` or `~`
  reaches its operand;
- the expected type `T` of `e?`: `e`'s payload, and nothing else of `e`
  ([LANG-18](#lang-18-errors));
- the expected type `T` of `a ?? b`: `a`'s payload and `b`. With none, `b` is checked against
  the payload type that `a` has;
- the expected type of a tuple, an `Inline` array or a `List` literal ([SEM-9](semantics.md#sem-9-inline-arrays)):
  each component or element;
- `bool` for a condition, a guard and each operand of `!`, `&&` and `||`; `u64` for an index, which a narrower unsigned index
  converts to ([LANG-21](#lang-21-operators)).

An ascription has the type it writes, and it is checked as `let t: T = e` checks its
initializer: the type is complete, a conversion below applies against it, and an `e` that
does not then have type `T` is refused here, at the innermost expression `T` reached. It is
not a cast: `(x : u64)` with `x: u8` is refused. It changes nothing else, so `(e : T)` is
evaluated, moved, viewed and cleaned as `e` is, and an ascribed place is that place. It
can fix a call's type parameters from its result. Alternatively, `f::[T](args)` fixes the
types directly ([LANG-12](#lang-12-generics)). Neither is a cast.

A closure omits its parameter types all together or not at all: one that writes some and
omits others is refused here, at the first parameter without a type. It may omit them only
where its expected type is a callable type with every parameter type fixed.
An omitted parameter whose type is still open is refused here, at the first parameter.
Each omitted type is exactly the expected parameter type. Modes are never omitted: the closure writes `take`, `mut` or `bytes` as the
callable type does, and one whose modes differ does not fit (LANG-13). Omitting the types
changes nothing else: the closure's kind, captures and fit are checked as if it had
written them. A top-level function still writes its whole signature (LANG-8).

An `if` without `else` has type unit, and an arm of type `Never` constrains nothing. An
expression whose type, after the conversions below, is not its
expected type is refused, at the innermost expression the expected type reached: in `if c
{ x } else { 0 }` checked against `u16` with `x: u8`, at `x`. This one rule covers every
source above.

The branches of one `if`, and the arms of one `match`, are **joined**: they are typed as the
arguments of one call are (step 2 below), each against what the ones before it have fixed,
and their one type is complete when the last has been typed. The value of a branch or arm
is its expression, the last expression of its block, or the value of a branch or arm of an
`if` or `match` in that position. Where that value is a variant or record constructor or a
call, a type parameter that it leaves open is a hole of the join, and the value of any
other branch or arm of the same join may fill it, an earlier one or a later one. So `if c {
None } else { Some(1u64) }` has the type `if c { Some(1u64) } else { None }` has, in a
`match` as in an `if`, and which arm fixes a type parameter never depends on their order. A
hole still open when the last branch or arm has been typed is refused by
[LANG-12](#lang-12-generics), at the first value that left it open. The join ends with its
`if` or `match`: no hole outlives it, and no later statement, use or exit fills one.

When the possible callback values of an expression differ only in suspension,
the result may wait if any value may wait. This includes the completing arms of
an `if` or `match`, the values of `break` in a `loop` and every exit of a labelled
block. When a closure's result is inferred, the same rule applies to its tail
and all of its `return` values. A written `nowait` requirement still applies to
every such value.

A call has exactly one argument per parameter, in order. A missing argument is refused at
the call's closing parenthesis, and an extra one at the first extra argument. A call
finds its type parameters and regions from its signature, expected result and arguments:

1. The checker unifies the call's declared result with its expected type before checking
   its arguments. The known parts fix type parameters and leave the rest as **holes**.
2. Arguments contribute type information in source order. A hole constrains nothing.
   Each argument receives the known parts of its instantiated parameter type. Tuples,
   record constructions and bracket literals pass those parts to their components.
   If an argument needs more context, the call uses the types it can find in the other
   arguments before checking that argument fully. Newly fixed types can supply context
   to further arguments. This applies through nested calls, so both `f(of(), x)` and
   `g(h(of()), x)` can use the type of `x` through the parameter and result types in
   the signatures.
3. An unsuffixed literal argument, or a tuple or `[..]` array whose every component
   is such an argument, takes its type from the resulting parameter type. Thus
   `f(1, x)` with `x: u8` types `1` as `u8`. Mixed aggregates and constructor
   fields still need an expected type at each unsuffixed component.

A closure that leaves out its parameter types is an argument that needs more context. The
call reads its other arguments first, wherever they stand, and then checks each such closure
against its callable type with the parts they fixed. So `fold(xs, fn(acc, x) { acc + x }, 0u64)`
takes `acc: u64` from `0u64` and `x` from `xs`. Nothing outside the call takes part: neither
a later statement nor another use of the result reaches back into it. Each argument is
checked once its types are known, and no choice is undone. A closure parameter whose type
is still open after the other arguments and the expected result is refused at that
parameter. Its `take`, `mut` or `bytes` is always written ([LANG-13](#lang-13-callables)),
and a top-level `fn` states its whole signature ([LANG-8](#lang-8-signatures)).

Argument evaluation and ownership checks follow source order ([LANG-6](#lang-6-evaluation-order)).
A constructor checks fields left to right with the types known so far, then checks its
unsuffixed literal fields against the resulting types.

So `let n: u16 = result.unwrap(int.parse(s))` fixes `unwrap`'s `T`, then
`parse`'s `T`, then `unwrap`'s `E` as `ParseError`. A parameter determined twice
differently is refused at the argument or result that determined it second. An argument
whose type differs from its parameter's written type at a part that is no type parameter
determines nothing twice: it is refused as an argument of the wrong type, naming the
expected and the found type, and the one variant of the expected type whose single payload
accepts the found type, including known type arguments, is named as available to wrap it.
[LANG-12](#lang-12-generics) names a type parameter that stays open after inference.
When every argument needs more context and none can fix a parameter, the refusal
names the open parameters of the enclosing call. Nothing is inferred across statements,
from a later use or between definitions. For `fn unit[F: float]() -> F { 1.0 }`, the expected
result in `let one: f32 = unit()` fixes `F`. The binding `let one = unit()` leaves it
open, and LANG-12 points at `one`. An unsuffixed number needs an
expected type ([LANG-3](syntax.md#lang-3-literals)); operands follow
[LANG-21](#lang-21-operators). There are no implicit conversions except these: `Never` to any type; a
`View[T]` of a plain `T` to `T` ([OWN-8](ownership.md#own-8-views)); a `Box`, `Rc`, `Arc` or
`Shared` to its payload, through nested holders, where its own type does not fit (OWN-8); a region value to its
view ([OWN-25](ownership.md#own-25-region-values-are-read-as-views)); `T in a` to `T in r`
when `a` outlives `r` ([MEM-6](memory.md#mem-6-roots)); an `IndexedSpan[T]` to a
`SeqSpan[T]`, for reading only, keeping its region, `W` and locator
([MEM-12](memory.md#mem-12-region-sequences)), never a `Writer`, a `Child` or a field's
declared encoding; a `u8`, `u16` or `u32` index to `u64`, zero-extended
([LANG-21](#lang-21-operators)); a top-level function name at a `StaticFn[F]` parameter to `code.describe(name)`
with the same expected descriptor type (PROG-9); and a callable to a callable type it fits ([LANG-13](#lang-13-callables)).
A conversion applies to an expression whose type is already synthesised, against its
expected type; it never settles a type parameter, which the steps above fix as written. So
a holder nested in a generic call whose result type was fixed from outside is refused, at
the argument that fixes the parameter second: bind the holder with `let` first, or ascribe
it.

```hirsel
fn f() -> u64 { let x: u64 = 7; x }
```
```hirsel
fn f() -> u64 { let x = 7; x }                            // refused: LANG-11, 7 has no expected type
```
```hirsel
type Slot { len: u32 }
fn set(mut s: Slot, n: u64) { s.len = option.unwrap(int.try_narrow(n)) }
fn pick(c: bool) -> u64 { let o = if c { Some(1u64) } else { None }; option.unwrap(take o) }
fn other(c: bool) -> u64 { let o = if c { None } else { Some(1u64) }; option.unwrap(take o) }
```
```hirsel
fn pick(c: bool) -> u64 { let o = if c { None } else { None }; 0 } // refused: LANG-12, at the first None: T is open
```
```hirsel
fn pick(c: bool) -> Option[u64] { let o = None; if c { o } else { Some(1u64) } } // refused: LANG-12, at o: no later statement fixes T
```
```hirsel
type N = Num(i64)
fn ev(n: N) -> i64 { match n { Num(x) => x } }
fn f(take o: Option[Box[N]]) -> i64 { ev(option.unwrap(take o)) }  // refused: LANG-11, at take o: T is N
```
```hirsel
fn fits(s: String) -> bool { match (int.parse(s) : Result[u8, ParseError]) { Ok(_) => true, Error(_) => false } }
fn first(s: String) -> Result[u64, ParseError] { let n = (int.parse(s) : Result[u64, ParseError])?; Ok(n + 1) }
fn none_first(v: Option[u64]) -> bool { (None : Option[u64]) == v }
fn empty() -> u64 { list.len((list.new() : List[u64])) }
```
```hirsel
fn widen(x: u8) -> u64 { (x : u64) }                      // refused: LANG-11, at x: u8 is not u64
```
```hirsel
fn apply(f: fn(u64, take String) -> u64, x: u64, take s: String) -> u64 { f(x, take s) }
fn g(take s: String) -> u64 { apply(fn(n, take t) { n + string.byte_len(t) }, 1, take s) }
fn h() -> u64 { let inc: fn(u64) -> u64 = fn(x) { x + 1 }; inc(2) }
```
```hirsel
fn apply(f: fn(u64, u64) -> u64, x: u64) -> u64 { f(x, x) }
fn g() -> u64 { apply(fn(a, b: u64) { a + b }, 1) }      // refused: LANG-11, at a: all or none
```
```hirsel
fn fold[A, T](xs: List[T], f: fn(A, T) -> A, take init: A) -> A { init }
fn total(xs: List[u64]) -> u64 { let sum = fold(xs, fn(acc, x) { acc + x }, 0u64); sum }   // 0u64 fixes A before the closure is read
fn wide(xs: List[u64]) -> u64 { fold(xs, fn(acc, x) { acc + x }, 0) }                       // the expected result fixes A
```
```hirsel
fn fold[A, T](xs: List[T], f: fn(A, T) -> A, take init: A) -> A { init }
fn total(xs: List[u64]) -> u64 { let sum = fold(xs, fn(acc, x) { acc + x }, 0); sum }   // refused: LANG-11, at acc: a bare 0 leaves A open
```
```hirsel
fn f(c: bool, x: u8) -> u16 { if c { x } else { 0 } }     // refused: LANG-11, at x: u8 is not u16
```
```hirsel
fn f(x: u8) -> u8 { x }
fn g() -> u8 { f(1, 2) }                                  // refused: LANG-11, at 2: f takes one argument
```

A call's argument-count or type refusal names the expected signature. Types in the
diagnostic use their defining package and module paths, so `std@1/upgrade/Socket`
and `core@1/core/Socket` remain distinct even though both are named `Socket`.

### LANG-12: Generics

A definition may take type parameters with bounds, `[T: key + send]`. A generic body is
checked once and uses only the bounds it declares
([OWN-23](ownership.md#own-23-generic-bodies)). A direct call to a named generic function
may write `path::[T, U](args)`, and a constant declared per type is read as `path::[T, U]`
([LANG-20](#lang-20-constants)). The list fixes every non-region formal in declaration order;
region formals are still inferred. Types are resolved at the call, checked against their
formal's bounds there, and add no value operands. A local callable, field, constructor or
monomorphic function cannot take this list. Missing or extra types are refused at `]` or
at the first extra type. Without a list, types are found from that one call, as LANG-11
orders it, or the call is refused here. In either case the substituted parameters and
result must fit under LANG-11.
A type argument that lacks a declared bound is refused at the written type if explicit,
otherwise at the call when the expected result fixed it, or at the value argument that did. An argument that
later agrees with it is not a second site. A type argument written in a type, as in
`Rc[HostFile]` for `Rc[T: shareable]`, that lacks a bound its parameter declares is refused
here, at that argument. A record or variant constructor is typed exactly as such a
call, its payloads the arguments: its type arguments are fixed by its expected type and its
own payloads, and one still open when the constructor has been typed is refused here.
When an open parameter of a call or constructor reaches the type of an untyped `let`,
the refusal points at the binding and names the missing parameter. The annotation
requires a complete type. Otherwise the refusal points at the expression that left the
parameter open. A later expression cannot fix a constructor's open parameter. A branch
or arm value keeps the parameter open until its join ends
([LANG-11](#lang-11-typing-is-local)). So `let x = None`, `let y = Ok(1u64)`, `let xs =
list.new()` and `let r = if c { None } else { None }` are refused without a written
type, on the binding or as an ascription (LANG-11), and
`None == v` is refused where `v == None` and `(None : Option[u64]) == v` are accepted. Each use of a
generic type writes its arguments. A numeric argument must satisfy its scalar family
bound at the same point as any other bound. A bounded record can carry a scalar in a
field, as in `type Pair[F: float] { left: F, right: F }`.

A type definition is refused when following its recursive references requires infinitely
many type instances. The refusal is at the field or variant payload that closes a growing
cycle, whether or not the definition is instantiated. A cycle grows when it feeds a
parameter back nested inside a type constructor; one that feeds its parameters back
permuted, closed or projected reaches finitely many instances and is accepted. Removed
fields and variants ([SEM-10](semantics.md#sem-10-codecs)) count.

```hirsel
fn same[T: key](a: T, b: T) -> bool { a == b }
```
```hirsel
fn same[T](a: T, b: T) -> bool { a == b }                 // refused: LANG-21, T is not key
```
```hirsel
fn keep(r: Option[Rc[HostFile]]) -> u64 { 0 }             // refused: LANG-12, at HostFile: not shareable
```
```hirsel
fn empty() -> u64 { list.len(list.new()) }                // refused: LANG-12, at list.new(): T is open
```
```hirsel
fn f() -> bool { let x: Option[u64] = None; x == Some(1u64) }
fn g(v: Option[u64]) -> bool { v == None }
```
```hirsel
fn f() -> bool { let x = None; x == Some(1u64) }          // refused: LANG-12, at x: T is open
fn h(v: Option[u64]) -> bool { None == v }                // refused: LANG-12, at None: T is open
fn g() -> u64 { let y = Error(1u64); 0 }                  // refused: LANG-12, at y: T is open
```
```hirsel
fn f(a: f64, b: f64) -> f64 { int.wrapping_add(a, b) }    // refused: LANG-12, at the call: f64 is not integer
fn g(a: f64, b: f64) -> bool { int.wrapping_add(a, b) == a }  // refused: LANG-12, at a: f64 is not integer
```
```hirsel
type Tree[T] { label: T, kids: List[Tree[T]] }
type Swap[A, B] { kids: List[Swap[B, A]] }               // two instances: Swap[A, B], Swap[B, A]
```
```hirsel
type Nest[T] = Leaf(T) | Deeper(List[Nest[(T, T)]])      // refused: LANG-12, at Deeper's payload: Nest[(T, T)] grows
```

#### Structural iteration

A generic function can inspect a type parameter with the `readable` bound and
construct it with `buildable` ([OWN-4](ownership.md#own-4-bounds)). The following
forms use ordinary `for` syntax. The binder names a token only in that body.
A token cannot be passed, stored, returned or captured. The checker validates
the body with a fresh member type under the declared structural bounds, even
when no call requests an instance. A closed instance uses direct projections,
calls, patterns and constructors. A recursive call shares the instance already
requested for its type arguments. For a structural function of one type
parameter, a direct self-call on a member of its record, sum, tuple or collection
follows the existing type graph. Such steps do not consume the limit on
recursive changes of type arguments. Constructing a new type such as `List[T]`
still does. As in any `for`, `continue` skips the rest
of the current iteration and `break` exits this iteration construct. Runtime
arguments are evaluated once in written order even when the shape does not
match. The case-change block of `pair` runs only on different tags.

```hirsel
fn visit[F: readable](a: F, b: F) {}
fn compare[T: readable](before: T, after: T) {
    for f in structure.fields::[T]() {
        visit::[f.Type](f.get(before), f.get(after))
    }
}
```

* `structure.fields::[T]()` visits a record or tuple in declaration order.
  Either bound admits metadata. `f.index` is a zero-based `u32`, `f.name` the
  declared name or the empty string for a positional member, and `f.has_default` says whether the declaration supplies
  a default. Only `readable` admits `f.get(x)`. Each named subject must have type
  `T`. Every projection in the iteration borrows the same member type `f.Type`
  under the ordinary view rules. A projection grants no mutation.
* `structure.cases::[T](x)` visits the active variant. Its token `v` has
  `name` and `index`, and `for f in v.fields() { ... }` visits its
  payload. `structure.pair::[T](x, y, { ... })` takes the block argument on
  different tags. Equal tags enter the body once, with projections aligned
  on the two inspected subjects. Each subject's tag is inspected once.
  `Option` has cases `None`, `Some` and `Result` has `Ok`, `Error`, in that
  order. A product has one unnamed case at index zero. The core record `Capacity` has the two fields `requested` and `available`. A `via` grant exposes
  one unnamed case with `v.is_opaque` true and one positional representation
  field, even when the owner is transparent. Construction always applies the owner conversion. All other cases have `v.is_opaque` false.
* `structure.scalar::[T, S]()` visits exactly when `T` is the specified integer,
  float, `bool`, `char`, `String`, `()` or `Bytes` type `S`. Under `readable`,
  `s.get(x)` lends an `S`. Under `buildable`, `s.make(value)` takes an `S`
  and yields `T`. `Bytes` is `List[u8]` and also admits list operations.
* `structure.items::[T](xs)` borrows a list, fixed array or SIMD vector in a counted
  loop with `item.Type` and `item.value`. `structure.entries::[T](m)` visits
  `Map[K, V]` in insertion order. Its token lends `e.key` and `e.value` of
  types `e.Key` and `e.Value`. Each member type has the `readable` bound.
* Under `buildable`, `structure.list::[T]()` visits once for `List[E]`.
  Its token has `b.Type` equal to `E` with `buildable`, `b.reserve(n: u64)`,
  `b.push(take item: b.Type)` and `b.finish() -> T`.
* `structure.array::[T]()` visits once for `Inline[E, N]` or `Simd[E, N]` under `buildable`.
  It exposes the same `b.Type` and a `u64` length `b.len` equal to `N`.
  `b.push(take item: b.Type) -> bool` appends one element or returns `false`
  before evaluating the operand when full. `b.finish() -> Option[T]` yields
  `Some` exactly when all `N` elements have been supplied. The length never
  multiplies the specialized loop body.
* `structure.map::[T]()` visits once for `Map[K, V]` under `buildable`.
  It exposes `b.Key: buildable + key`, `b.Value: buildable`, `b.reserve(n: u64)`,
  `b.insert(take k: b.Key, take v: b.Value) -> Option[b.Value]` and
  `b.finish() -> T`. A new key appends and returns `None`. A duplicate
  keeps the original key and its position, replaces the value and returns
  `Some` of the old value. For all three builders, `finish` consumes the
  token. Ordinary cleanup releases the initialized elements and storage
  on an early exit, including `?`, or an incomplete array finish.
* `structure.ordered::[T](tag)` and `structure.slots::[T](tag)` select one
  case by zero-based index. An unknown index or inapplicable shape executes
  no body. In the ordered form `s.make(expr)` evaluates `expr` once per field
  in declaration order with `s.Type` and the field metadata in scope.
  In the keyed form the caller may visit `s.fields()` repeatedly, compare
  keys or indices, and call `f.put(expr)` on the selected field. A full slot
  reports `f.filled`. Two unconditional puts in the same block are refused.
  A dynamic duplicate returns `false` before evaluating its operand. A
  successful put returns `true`. The same duplicate rules apply to
  `f.put_default() -> bool`. It evaluates the declared default once into an
  empty slot and returns `true`, or returns `false` without evaluation when
  full or when there is no declared default. The implicit `Absent` of
  `std.presence.Presence[T]` belongs to decoding. It gives neither
  `f.has_default` nor a successful `f.put_default()`. `s.finish()` consumes
  the slots and requires every slot filled, including defaulted fields. Both
  `finish` and ordered `make` yield `Option[T]`. Missing fields or a refused
  owner conversion give `None`. See [T1](ownership.md#own-26-the-transition-table)
  for cleanup.

### LANG-13: Callables

A callable type has one of three kinds, written in the type:

| type | admits | kind | size |
|---|---|---|---|
| `fn(A, mut B, take C) -> R` | top-level functions and closures that capture nothing | plain, `send` | 8 |
| `own fn(..) -> R`, `own[send] fn(..) -> R` | the above, and **owning closures** (LANG-14); `own[send]` only those whose captures are all `send` | own; `send` only with `[send]` | 16 |
| `scoped[view] fn(..) -> R` | a scoped closure whose fully transitive capture descriptor (OWN-21), its own entries with those of every scoped callback it invokes, passes on, returns or stores, has view entries only; and plain and owning callables | scoped | 16 |
| `scoped fn(..) -> R` | any closure, and the above | scoped ([OWN-21](ownership.md#own-21-scoped-callbacks)) | 16 |

The bracket of an owning callable type parses `view` or any bounds (LANG-5) but holds
nothing but `send`: `view`, any other bound, or a second bound, is refused here, at the
first name unless that is `send` and otherwise at the second. The bracket of a scoped
callable type holds nothing but `view`, and a bound there is refused here, at the first
bound name. A scoped callback the closure received as an unqualified `scoped fn` has an
unknown descriptor and counts as a `mut` entry; its `mut` and `take` parameters are not
captures, and each activation checks them (OWN-9 to OWN-11). The descriptor is summarized
where the closure is defined, and a closure that does not fit is refused here; the
diagnostic points at the first `mut` entry. A `scoped[view] fn` fits a `scoped fn` of the
same parameters and result, losing its promise; a `scoped fn` never fits a `scoped[view]
fn`. Its result names no anchor but a region (OWN-20). An owning closure is never `shareable`
([OWN-4](ownership.md#own-4-bounds)). A callable type may require `nowait`, `noalloc` or
`nofail` (LANG-8). A non-waiting callable fits both `fn() nowait` and `fn()` when
it takes no arguments and returns `()`. A callable that may wait fits only the
second of those types. A `nofail` callable fits a `noalloc` type, and either fits a
type with neither word. A callable fits a callable type when its parameter modes
and types and its result are identical, its kind is admitted, and it meets all
the expected effect bounds. A callable that does not fit is
refused here, at the callable.
The refusal names the expected and the found callable type and the first part that differs:
a parameter by position, the result, the marks, or the kind.
A result's written anchors ([OWN-20](ownership.md#own-20-scoped-results-name-their-anchor))
are part of it. A callable type may name a parameter so that a later type can refer to it.
Such a name belongs to that callable's header, even if an enclosing formal has the same name.
A callable type with no anchor on its result promises a result of the caller's own, so a function
that lends its result (`-> View[T] in p`) does not fit it: pass one that returns a `clone`.
A callable's scoped result must name a region anchor; an unanchored scoped result is refused
at the written result type (OWN-20).
A parameter's mode is unmarked, `mut`, `take`, `bytes` or `steps`, so a function with a `bytes`
or `steps` parameter has a callable type such as `fn(bytes u64) -> u64` or `fn(steps u64) -> u64`.
Calling a callable never consumes it and follows the modes of a direct call, `bytes e` and `steps e`
included ([OWN-7](ownership.md#own-7-parameter-modes)). Any call through a callable may allocate. Cleaning an owning closure
cleans its captures, including any communication handles allowed by LANG-14. That cleanup
is mechanical: it runs no user finalizer and admits nothing
([FAIL-13](failure.md#fail-13-mechanical-release)).

```hirsel
fn apply(f: fn(u64) -> u64, x: u64) -> u64 { f(x) }
fn main_like() -> u64 { apply(fn(x: u64) -> u64 { x + 1 }, 1) }
```
```hirsel
fn run(take f: own[send] fn() -> u64) -> u64 { f() }
```
```hirsel
fn sized(bytes n: u64) -> u64 { n }
fn f() -> u64 { let h: fn(bytes u64) -> u64 = sized; h(bytes 7) }
```
```hirsel
fn sized(bytes n: u64) -> u64 { n }
fn f() -> u64 { let h: fn(u64) -> u64 = sized; h(7) }     // refused: LANG-13, at sized: bytes differs
```
```hirsel
fn run(take f: own[shareable] fn() -> u64) -> u64 { f() }   // refused: LANG-13, at shareable
```
```hirsel
fn apply(f: fn(u64) -> scoped fn(u64) -> u64, a: u64) -> u64 { let g = f(a); g(1) } // refused: OWN-20, the result names no anchor
```
```hirsel
fn keep(take s: String) -> fn() -> u64 { fn() -> u64 { string.byte_len(s) } } // refused: LANG-13, captures s
```
```hirsel
type T { name: String }
fn name(t: T) -> View[String] in t { view t.name }
fn size(t: T, f: fn(T) -> String) -> u64 { string.byte_len(f(t)) }
fn f(t: T) -> u64 { size(t, name) }                       // refused: LANG-13, name lends its result
```

### LANG-14: Captures

A closure's captures are the locals of enclosing scopes that its body names; naming
`r.f` captures `r`. A closure written `scoped fn`, or whose expected type is a `scoped fn`,
is scoped: a capture it only reads is a view of the place it reads and a capture it
assigns or lends `mut` is a `mut` loan of that place, held while its capture descriptor is
active ([OWN-21](ownership.md#own-21-scoped-callbacks)), and it never moves a capture. Any other
closure with captures is an **owning closure**: creating it admits one environment block
([MEM-24](budgets.md#mem-24-logical-charges)) and then copies its plain captures into it and
moves the others, whose slots become moved ([OWN-5](ownership.md#own-5-availability)); its
literal has type `own fn(..) -> R`, `own[send]` when every capture is `send`. A refused
environment admission raises the failure `Capacity` ([MEM-21](budgets.md#mem-21-admission))
before any capture is moved, and the captures stay in their slots for the failure's cleanup
([T1.2](ownership.md#own-26-the-transition-table)). Its body reads captures as views and
cannot move, assign or lend them `mut`. An owning closure may capture only a value whose
type summary ([OWN-2](ownership.md#own-2-type-summaries)) holds no capability, view,
scoped value, region reference, raw handle or resource other than `Latest`, `Sender` and
`Receiver`, at any depth. The check includes the payload types of `Latest` and `Receiver`,
also at any depth: a `Latest` must not expose a grant through `latest.read`, and cleaning a
`Receiver` must not run a queued item's user finalizer
([CONC-9](tasks.md#conc-9-queue-drop)). The payload type of a `Sender` is unrestricted,
whether the `Sender` is the capture or lies inside it: a `Sender` is write-only
(contravariant), so it exposes no item, and cleaning it drops no queued item, which only
cleaning the `Receiver` does. The handles move into
the environment like other non-copyable captures; a borrowed handle cannot be captured.
The callable type does not name its environment, so both `own fn` and `own[send] fn` may
hold communication resources in their type summaries. Other resources and capabilities
reach a closure as call arguments. A type parameter, or `Wrap[T]` for
`type Wrap[T: plain] { item: T }`, may hold a capability unless its bounds exclude it;
`T: inert` and `Wrap[T]` for `T: codec` may be captured
([OWN-4](ownership.md#own-4-bounds)). The environment holds the captures in the order the
body first names them, and cleaning it cleans them in reverse.

```hirsel
fn counter(take base: List[u64]) -> own fn(u64) -> u64 {
  fn(x: u64) -> u64 { x + list.len(base) }
}
```
```hirsel
fn counter(base: List[u64]) -> own fn(u64) -> u64 {
  fn(x: u64) -> u64 { x + list.len(base) }                // refused: LANG-14, base is a view
}
```

### LANG-15: Blocks and labels

A block, `loop`, `while` and `for` are expressions. A block's value is its last
expression. A `loop` evaluates to the value of the `break` that leaves it; `while` and `for`
evaluate to unit. The body of a `loop`, `while` or `for` is checked against unit
(LANG-11), so a value it should keep is bound or discarded with `;`. Any of them may carry
a label, `'l:`. `break v` leaves the innermost loop with `v`, `break 'l v` the labelled
block or loop; `continue` selects the innermost loop or the labelled one. The condition of a
`while c`, the subject of a `while let p = e` and the `limit` of any loop are outside that
loop: a `break` or `continue` in one acts on the loop around it, and cannot name its own
label. A label cannot shadow an active label, and no exit crosses a closure. These are
refused at the exit: a `break` or `continue` with no loop to leave, a `continue` whose label
names a block, and a `break` with a value out of `while` or `for`, which have no value to
give.
A labelled block ends at its last expression and at each `break` that leaves it, and a
`loop` at each `break`. Where that value owns storage, all of them give a view or all give
an owned value, as the branches of an `if` do; the first that differs from the first is
refused by [LANG-11](#lang-11-typing-is-local).
An `if` or `match` arm, or such a value, that names a place without `take` where the
result is only viewed gives a view of that place. Beside an owned value that place would
have to be copied, so LANG-11 refuses it: write `clone(..)`, `take` a place the function
owns, or make every one of them a view. A literal or a constant may stand beside either.
Every exit cleans up the scopes it leaves ([FAIL-8](failure.md#fail-8-exit-edge-cleanup)).

```hirsel
fn find(xs: List[u64], k: u64) -> Option[u64] {
  let mut i: u64 = 0
  loop { if i == list.len(xs) { break None }; if xs[i] == k { break Some(i) }; i += 1 }
}
```
```hirsel run
pub fn main() -> Result[(), Exit] {
  let mut n: u64 = 0
  loop {
    while ({ if n == 3 { break }; true }) { n += 1 }
    n += 100                              // never runs: the `break` leaves the `loop`
  }
  assert(n == 3)
  let left = loop {
    while let Some(k) = ({ if n == 5 { break n }; Some(n) }) { n = k + 1 }
    n += 100                              // never runs: the `break` gives the `loop` its value
  }
  assert(left == 5)
  Ok(())
}
```

Output:

```text
```

Outcome: success.

```hirsel
fn f(c: bool) { while ({ if c { break }; true }) {} }     // refused: LANG-15, no loop around the while
```
```hirsel
fn f(xs: List[u64]) { 'a: while let Some(_) = ({ if list.is_empty(xs) { break 'a }; list.get(xs, 0) }) {} }  // refused: LANG-15, 'a is not around the subject
```
```hirsel
fn f(c: bool) -> u64 { 'b: { if c { continue 'b }; 1 } }  // refused: LANG-15, 'b labels a block
```
```hirsel
fn f(c: bool) { while c { break 5 } }                     // refused: LANG-15, while has no value
```
```hirsel
fn f(c: bool, a: String) -> u64 { string.byte_len('b: { if c { break 'b string.new() }; view a }) }  // refused: LANG-11, at string.new(): the tail gives a view
```

### LANG-16: Loops

`loop` repeats until a `break`. `while c` and `while let p = e` test before each iteration.
`for x in e` iterates exactly the sources of [SEM-6](semantics.md#sem-6-iteration), in its
modes; `for take x in e` consumes an own `List` and `for take (k, v) in e` an own `Map`, and
no other iteration consumes in v1. A `for` pattern is irrefutable. Bindings made by one iteration end with it
([OWN-17](ownership.md#own-17-loops)). To walk a String's UTF-8 scalars, start at byte
offset zero and advance to the byte offset returned by `string.next_scalar` on
each iteration.

```hirsel
fn scalars(s: String) -> u64 {
  let mut n: u64 = 0
  let mut at: u64 = 0
  while let Some((_, next)) = string.next_scalar(s, at) { n += 1; at = next }
  n
}
```

`loop limit n` and `while c limit n` state the most iterations the loop may run. `n` is a
`u64` evaluated once, before the first condition test, and its temporaries end there.
Entering the body an `n + 1`th time fails with `Fail("loop limit")` at the `limit`, and the
body does not run; a `while` whose condition becomes false after `n` iterations completes,
and `limit 0` fails at the first entry. The limit is not a result and cannot be observed
except through `isolate` ([FAIL-16](failure.md#fail-16-isolation)); it is independent of a
step bound ([MEM-30](budgets.md#mem-30-step-bounds)), and whichever trips first wins.
`loop forever` and `while c forever` state that the loop has no limit and change nothing
else. A `for` takes neither: its sources are finite (SEM-6). In a package whose manifest
sets `stated_loops` ([hdata](hdata.md#package-fields)), a `loop` or `while` with neither in
the package's own sources, its `tests.sources` included, is refused here at its keyword.
The key never reaches a dependency, whose loops compile as its own manifest says.

```hirsel
fn find(xs: List[u64], want: u64) -> Option[u64] {
  let mut i: u64 = 0
  while i < list.len(xs) limit list.len(xs) { if xs[i] == want { return Some(i) }; i += 1 }
  None
}
fn serve(xs: List[u64]) -> u64 { let mut n: u64 = 0; loop forever { n += list.len(xs) } }
```
```hirsel
fn total(xs: List[u64]) -> u64 { let mut s: u64 = 0; for x in xs limit 3 { s += x }; s }   // refused: LANG-5
```

The limit counts entries, so `laps(3, 3)` completes, and is read once, so raising `cap`
in the body does not extend the last loop, which fails at its third entry:

```hirsel run
fn laps(cap: u64, want: u64) -> u64 {
  let mut i: u64 = 0
  while i < want limit cap { i += 1 }
  i
}

pub fn main() -> Result[(), Exit] {
  if laps(0, 0) != 0 || laps(3, 3) != 3 { return Error(Exit(status: 1)) }
  let mut cap: u64 = 2
  let mut n: u64 = 0
  let tens = loop limit cap { n += 1; if n == 2 { break n * 10 } }
  if tens != 20 { return Error(Exit(status: 2)) }
  while n < 10 limit cap { cap += 10; n += 1 }
  Ok(())
}
```

Output:

```text
```

Outcome: failure, primary cause `Fail("loop limit")` at 13:16.

```hirsel run
pub fn main() -> Result[(), Exit] {
  loop limit 0 { return Ok(()) }
}
```

Output:

```text
```

Outcome: failure, primary cause `Fail("loop limit")` at 2:8; the body never runs.

### LANG-17: Match

`match` on a closed sum must name every inhabited variant in an unguarded arm.
This includes `Option` and `Result` and a sum read through a holder
([OWN-8](ownership.md#own-8-views)). Alternatives can share a body and a constructor
can ignore any or all of its payload. Neither `_` nor a binding (including `take`
or `mut`) supplies a missing tag. An arm with a guard supplies no unconditional
coverage. A variant with no possible value, such as `Some` in `Option[Never]`,
and the hidden constructors of an opaque sum outside its defining module
need no arm.

The same rule applies to a tuple position or a payload field if any arm tests
a variant there. Each position is checked separately, by field and enclosing
constructor. For example, `(Red, _)` and `(Green, _)` suffice for two colors
paired with an ignored option. Once an arm tests `Some` in the second position,
an unguarded arm must also name `None` there. A position that no arm tests needs
no enumeration. An unguarded arm that leaves a field out, as `Some(..)` does, ignores
that field and everything inside it, so the variants other arms test there need no
completion. A `_` written in the field does not. Ordinary exhaustiveness still checks
the combinations of values.
Scalar defaults and the patterns of `if let`, `while let` and `let ... else`
are unaffected.

```hirsel
type Color = Red | Green | Blue(u64)
fn warm(c: Color) -> bool { match c { Red => true, Green | Blue(..) => false } }
```
```hirsel
type Color = Red | Green
fn warm(c: Color) -> bool { match c { Red => true, _ => false } }   // refused: LANG-17, Green missing
```

`match` is exhaustive over the scrutinee's type, and arms are tried in order. A guard `p if g
=> e` is a `bool` expression that may not move, assign or lend `mut`, and a guarded arm
never counts toward exhaustiveness. Patterns are literals, closed ranges `a..=b` of
integers or `char`, names, `_`, tuples and variants with labelled or positional fields, and
`..` for remaining fields. Closed scalar range patterns (and literal patterns against them)
across unguarded arms of one `match` must be pairwise disjoint; an overlap is refused at
the later pattern (`compiler/hirsel-compiler/tests/range_laws.hirsel:60`). A bare name in a
pattern whose first character is an uppercase ASCII letter must resolve to a variant; if it
does not, it is refused at that name rather than binding a variable. Lowercase bare names
bind as variables. A labelled field's pattern may be its label alone, punned as in
construction ([LANG-9](#lang-9-nominal-types)): `Rect(w, h)` is `Rect(w: w, h: h)` and binds
`w` and `h`, and `Point(x, ..)` binds only `x`. A bare name among labelled fields that is not a
field's label is refused here, at that name. A literal pattern matches exactly when `scrutinee == literal` is
true, and is refused here wherever that `==` would be refused
([LANG-21](#lang-21-operators)). Floats are not `key`, so a float literal is never a
pattern. Use `float.total_order` for total ordering, or `float.eq`, `float.lt`, `float.le`,
`float.gt` and `float.ge` for IEEE 754 comparisons. `let p = e` needs an irrefutable pattern; `let p = e else { .. }`
takes a refutable one, and its `else` block has type `Never`. `if let` and `while let` take
refutable patterns. Arms of an owned scrutinee bind by
[OWN-15](ownership.md#own-15-match-on-an-owned-value). Inside a constructor or tuple
pattern of a `match` arm, an `if let` or a `while let`, a name may be marked `take`
(`Some(take s)`) or `mut` (`File(mut f)`); `mut x` names the matched place of a writable
scrutinee rather than binding a value (OWN-15). A `mut` binding that is an arm's whole
pattern is refused here, at the binding. A `take mut x` binding makes `x` a writable local
owner in a `match` arm, an `if let`, a `while let`, a `?=>` mapper arm, a `let` or a
`let .. else`.

In the pattern of a `let` or `let .. else`, `mut x` instead makes `x` a new writable local
that holds what `x` alone would bind, so `if let Some(mut n) = o { n += 1 }` writes into
`o`, while `let Some(mut n) = take o else { .. }` makes a local `n` and writing it writes
nothing else. The value must then be a temporary or a `take`: where it is a place that isn't
taken, such as `o`, `r.count` or `xs[0]`, `mut x` is refused here, at the binding, for a
plain part too, because a write to `x` would not reach the place. Use `if let` or `match` to
write into the place, or bind `n` and then `let mut m = n` for a copy. `take mut x` is
refused here as the whole pattern of a `let`, where `let mut x = take ..` says it, and `mut`
and `take mut` are refused here in a `for` pattern, both at the binding.

An or-pattern `P1 | P2` tests alternatives from left to right against the same value.
Its coverage is the union of their coverage. Each alternative must match the scrutinee
type and bind the same set of names, with the same type and binding mode for each
name. Each name denotes one local. The first matching alternative supplies its value
or place.
An arm guard runs once after the first matching alternative. A false guard continues
at the next arm. In a mapper arm, group an outer alternation as `|(A | B)|`.

In `if let P = e && predicate`, the condition evaluates `e` once and tests `P`.
Only a match evaluates the boolean predicate, with the same restrictions on moves,
assignment and mutable loans as a match guard. Either failure selects the else branch.
Parentheses keep a boolean operation inside the scrutinee. In `while let`, the entire
expression after `=` is the scrutinee.

```hirsel
type Shape = Circle(f64) | Rect(w: f64, h: f64)
fn area(s: Shape) -> f64 { match s { Circle(r) => 3.14 * r * r, Rect(w: w, h: h) => w * h } }
```
```hirsel
type Shape = Circle(f64) | Rect(w: f64, h: f64)
fn area(s: Shape) -> f64 { match s { Circle(r) => 3.14 * r * r, Rect(w, h) => w * h } }
```
```hirsel
type Shape = Circle(f64) | Rect(w: f64, h: f64)
fn area(s: Shape) -> f64 { match s { Circle(r) => 3.14 * r * r } }   // refused: LANG-17, Rect missing
```
```hirsel
fn zero(x: f64) -> u64 { match float.total_order(x, 0.0) { Equal => 1, Less | Greater => 2 } }
```
```hirsel
fn zero(x: f64) -> u64 { match x { 0.0 => 1, _ => 2 } }   // refused: LANG-17, f64 is not key
```
```hirsel
fn read_some(mut input: Option[HostFile], mut buf: Bytes) -> Result[u64, IoError] {
  match input { Some(mut f) => host.read(mut f, mut buf), None => Ok(0) }
}
```
```hirsel
fn whole(mut s: String) { match s { mut t => {} } }      // refused: LANG-17, a mut binding is a payload
```
```hirsel
fn unpack(take o: Option[String]) { let Some(mut s) = o else { return } }  // refused: LANG-17, `o` isn't taken
```
```hirsel
fn first(p: (u64, u64)) -> u64 { let (mut a, b) = p; a += b; a }   // refused: LANG-17, `p` isn't taken
```
```hirsel
fn bump(mut o: Option[u64]) { if let Some(mut n) = o { n += 1 } }   // writes into `o`
fn bumped(take o: Option[u64]) -> u64 { let Some(mut n) = take o else { return 0 }; n += 1; n }   // `n` is a local
```

### LANG-18: Errors

Expected failures are `Result[T, E]` values. `e?` on `Result[T, E]` evaluates to the `Ok`
payload, or exits the function with `Error` of the same payload; the
function's error type must be exactly `E`. `e?` on `Option[T]` in a function returning
`Option` exits with `None`. `?` always exits the innermost enclosing function or closure
body; no bound or region scope stops it.

What `e?` does to its operand follows from where the operand lies:

- A fresh value, or a whole slot that the function owns, whose type moves
  ([OWN-3](ownership.md#own-3-kinds)) is consumed. Its payload moves out.
- An operand of a copyable type is copied, and its place stays live.
- A borrowed place of a type that moves keeps its value. A view parameter, a field, an
  element and a name that a pattern binds by view are such places.
- A call that returns a view, and an option of a view, lend their payload. It stays with the
  owner it was lent from.

Reading the payload of a borrowed place reads it where it lies while nothing can write or
move that place. Keeping the payload, changing it, or reading it after its place may have
changed takes a copy, and so does exiting with an error that owns storage. Such a copy can
allocate, as `clone` does. `e?` never copies a lent payload: keeping it is refused
([OWN-8](ownership.md#own-8-views)). A resource has no copy, so `e?` is refused where it
would need one at any depth of the payload or the error. A `noalloc` body is refused any of
these copies ([LANG-8](#lang-8-signatures)).

`a ?? b` supplies a default instead of leaving. It is `match a { Some(v) => v, None => b }` for
an `Option[T]` and `match a { Ok(v) => v, Error(_) => b }` for a `Result[T, E]`, whose error
it releases. Both sides give `T`, and `b` runs only when `a` is `None` or `Error`. `b` can also
leave: `return e`, `break` and `continue` have type `Never` and fit any `T`, as in
`let n = next(p) ?? return None`. What `??` does to `a` is what that `match` does, which is not
what `e?` does to an owned slot: a fresh payload moves out, a payload a call lends stays lent,
and a place is read where it lies. Giving away the payload of an owned slot of a type that
moves is written `take a ?? b`, and keeping a borrowed one is refused
([OWN-8](ownership.md#own-8-views)). Any other left operand is refused by
[LANG-21](#lang-21-operators).

```hirsel
fn port(text: String) -> u16 { int.parse(text) ?? 8080 }
fn name(take given: Option[String]) -> String { take given ?? "anonymous" }
fn sum(xs: List[Option[u64]]) -> u64 { let mut n = 0u64; for x in xs { n += x ?? continue }; n }
```
```hirsel
fn name(given: Option[String]) -> String { given ?? "anonymous" }   // refused: OWN-8, given keeps its payload
```

A different error type is converted at the exit with a **mapping propagate**, `e ?=> m`,
or with `match`. The enclosing function returns `Result[_, F]`. `e ?=> m` evaluates to the
`Ok` payload of a `Result[T, E]` operand and to the `Some` payload of an `Option[T]`
operand. It treats a fresh value, an owned slot and a copyable operand as `e?` does, and is
stricter for a borrowed place: one whose type moves is refused, even where `e?` would read
it. A lent payload stays lent through a chain such as `(e ?=> m) ?=> n`. Keeping it is
refused when a call lent it. When a name for an option of a view lent it, keeping or changing
it takes a copy. An error that lies in a lent payload is copied for the mapper, unless the
mapper discards it.
Only on `Error(x)` or `None` does it evaluate the mapper and exit with `Error` of the mapped
value. The input to the mapper is the error payload `x: E` or `(): ()`, respectively.
The **mapper** `m` is one of:

- a path naming a variant of `F` whose one payload has type `E`, as `?=> Io`;
- a path naming a callable, a function or a local, that applied as `m(take x)` has result
  type `F`, as `?=> json.wrap`;
- an expression of type `F`, as `?=> Invalid` or `?=> Short(n)`. The error payload
  is discarded as with `|_|`. Parentheses make a callable path a value expression;
- an inline arm `|p| v`: `p` an irrefutable pattern over `E`, binding `x` as `let p =
  take x` would, and `v` an expression of type `F`, as `?=> |(c, _)| Full(c)` or
  `?=> |_| Invalid`. The arm is code of the enclosing function, not a closure: it captures
  nothing, may name the function's locals, and its own `?` exits that function.

The enclosing result supplies the expected type `F`. A payload-taking variant or callable
path is applied with `take E`. A value expression or inline arm can use the enclosing
locals and its own `?` exits that function. The mapper runs before leaving any scope.
The exit then stages the mapped `Error` as its pending result and cleans the exited scopes
([FAIL-9](failure.md#fail-9-pending-results)).

The operand's type determines which exit `?` or `?=>` takes. The known parts of the
expected type of `e?` reach `e` as its success payload. The operand determines its own
`Result` or `Option` shape and its error type.
A type argument that only the error would fix is refused by
[LANG-12](#lang-12-generics) at its call; the error type is written on a binding or an
ascription, `(receipt() : Result[u64, ParseError])?`. An expression statement whose
value is a `Result` is refused; `let _ = e` discards it explicitly.

```hirsel
fn half(n: u64) -> Result[u64, ParseError] { if n % 2 == 0 { Ok(n / 2) } else { Error(OutOfRange) } }
fn quarter(n: u64) -> Result[u64, ParseError] { let h = half(n)?; half(h) }
```
```hirsel
fn half(n: u64) -> Result[u64, ParseError] { Ok(n / 2) }
fn quarter(n: u64) -> Result[u64, ParseError] { half(n); Ok(0) }   // refused: LANG-18, unused Result
```
```hirsel
type Row { cells: Option[List[u64]] }
fn first(r: Row) -> Option[u64] noalloc { let cells = r.cells?; Some(cells[0]) }   // reads r.cells in place
fn keep(r: Row) -> Option[List[u64]] { let cells = r.cells?; Some(cells) }         // copies the list
```
```hirsel
type Row { cells: Option[List[u64]] }
fn keep(r: Row) -> Option[List[u64]] noalloc { let cells = r.cells?; Some(cells) }   // refused: LANG-8, this copies the list
```
```hirsel
fn size(w: Option[String]) -> Result[u64, u64] { let s = w ?=> 0; Ok(string.byte_len(s)) }   // refused: OWN-8, w is borrowed
```
```hirsel
fn receipt[E]() -> Result[u64, E] { loop {} }
fn f() -> Result[u64, ParseError] { let r: Result[u64, ParseError] = receipt(); let n = r?; Ok(n) }
```
```hirsel
fn receipt[E]() -> Result[u64, E] { loop {} }
fn f() -> Result[u64, ParseError] { let n: u64 = receipt()?; Ok(n) }   // refused: LANG-12, at receipt(): E is open
```
```hirsel
type ReadError = Parse(ParseError) | Short(u64)
fn half(n: u64) -> Result[u64, ParseError] { Ok(n / 2) }
fn read(n: u64) -> Result[u64, ReadError] { let h = half(n) ?=> Parse; Ok(h) }
fn mark(n: u64) -> Result[u64, ReadError] { Ok(half(n) ?=> Short(n)) }
```
```hirsel
fn half(n: u64) -> Result[u64, ParseError] { Ok(n / 2) }
fn f(n: u64) -> Option[u64] { Some(half(n) ?=> |_| 0) }   // refused: LANG-18, the function returns an Option
```

### LANG-19: Recursion

Functions may call each other and themselves freely; each call's signature is all the
caller needs. An activation past the task's stack allowance fails with the cause `Stack`
([FAIL-17](failure.md#fail-17-stack-exhaustion)). Mechanical release ([FAIL-13](failure.md#fail-13-mechanical-release)) uses
constant stack whatever the depth of the value. A finalizer never fails with `Stack`: a native
build refuses one that can recurse.

### LANG-20: Constants

`const N: T = e` declares a manifest or computed constant. `const _` declares an assertion. Its initialiser
`e` is a **closed expression**: it names literals, constants, functions and types, and no
local or parameter. `const N[T]: U = e` declares a constant for each type it is asked for
(**Constants per type**, below). Hirsel has no other compile-time code: no marker on a function, no
parameter that takes a compile-time value and no compile-time block ([reserved](reserved.md#not-in-v1)).

**Two kinds of constant, one keyword.** A **manifest constant expression** uses only
literals, operators, tuples, records, plain values, `Inline` array constructions, manifest constants, the
toolchain constants below, `bytes[T]` and `plain[T]` ([MEM-33](budgets.md#mem-33-reading-a-logical-charge));
it calls no function, except `simd.splat` as **Vectors in constants**, below, allows. A constant
whose initialiser is one is a **manifest constant**. A **computed constant** is one whose initialiser calls any other function or names a computed
constant, and every constant whose own type is `FrozenBytes`. Which kind a constant is follows from its type, its initialiser and the
constants it names, without running anything.

- **Manifest constants** are evaluated once, before any body is checked, in dependency
  order, by the rules of [semantics](semantics.md). They belong to the declarations: types,
  retention ([PROG-6](programs.md#prog-6-one-meaning)) and checking may read their values.
  [SEM-9](semantics.md#sem-9-inline-arrays) defines which manifest constants can supply
  an `Inline` length.
- **Computed constants** are evaluated after their initialiser and
  every function it can reach are checked. The initialiser's retained code
  ([PROG-10](programs.md#prog-10-code-addresses)) runs as a call with no argument, with the
  meaning the reference evaluator gives it, under the budget of
  [MEM-34](budgets.md#mem-34-constant-budgets). Nothing decided before that reads a computed
  constant's value: no type, no retention (PROG-6) and no judgment of the checker depends on
  it, so a computed constant is opaque to checking. A body that reads one reads its value at
  run time (PROG-10), and an engine may still fold it.
- **Every computed constant is evaluated.** Whenever a package is checked or built,
  `hirsel check` included, each computed constant it declares is evaluated, whether or not
  any code reads it. So acceptance never depends on the command or on what an entry reaches.

**What an initialiser may call.** It may call any function, with no marker on the function,
except these:

- A function that may wait. An initialiser must never wait, so the checker refuses
  the call before anything runs.
- A function that needs a capability. The initialiser holds none to pass: authority enters a
  program only through its entry ([CAP-1](capabilities.md#cap-1-authority-is-explicit)). Calls
  requiring one, including every form of task spawn, are type errors. Task set
  operations such as `task.len`, `task.add` and `task.try_add` require an opaque
  `TaskSet` that a constant cannot construct.
- A function on the **closed list** below, or a foreign function
  ([FFI-2](foreign.md#ffi-2-foreign-modules)). These take no capability, so typing admits
  the call. Reaching one while the initialiser runs refuses the constant, with the call
  chain. A foreign function runs on the host's stack
  ([FFI-7](foreign.md#ffi-7-host-stack-and-waits)) and cannot run for another target. The
  closed list holds the core functions that make authority, provider-held keys or task
  objects, or that read the run itself:
  - every function of core module `provide`, which makes virtual providers, and so
    capabilities, from nothing;
  - `secret.seal` and `schedule.quic_initial`, which make a `Secret[Bytes]` and a `Schedule`,
    whose key material a provider holds outside the run;
  - `channel.new`, `channel.sender`, `conn.new`, `conn.client`, `latest.new`,
    `latest.handle` and `flow.new`, which make task objects ([tasks](tasks.md));
  - `runtime.root_limit`, which reads the run's limit; `task.check_cancel` and `task.yield`,
    which read its cancellation; `unique.new`, which makes a fresh identity; and `code.revision`, whose
    value depends on how the compiler lowers code
    ([PROG-9](programs.md#prog-9-code-descriptors)).

  The list is closed, and only core extends it. A core function added later that makes one
  of these things or reads the run joins the list in the change that adds it. Every other
  core function means in an initialiser what it means at run time.

**Not run yet.** A constant cannot run the core functions listed below. Reaching one refuses the
constant, and the refusal names the function (`it calls X, which a constant cannot run yet`) with
the chain of calls. Its arguments are not evaluated first, so an argument that would fail does not
change the refusal. When another core function reaches one in its own body, the refusal names the
core function that code outside core called. That can depend on the input: `hashbank.draft` is
refused for more rows than a small bank holds.
Every function that makes an `Arc`, an `Rc`, a `Cell` or a `Log` is listed, so a computed constant
never holds one and no constant runs a function that takes one. A run may compute with vectors, but
its value holds none: only a manifest constant may hold a vector (**Vectors in constants**, below).

A `region` block refuses a constant too. So does building a resource: a constant runs no finalizer,
so reaching the constructor of a resource type refuses it, wherever the constructor is. The refusal
names the type and the chain of calls, or, when core builds the resource, the core function that
code outside core called.

The functions, by module:

- `arc`: `new`;
- `argon2`: `id`, `derive`;
- `box`: `new`, `unbox`;
- `cell`: `new`, `into_inner`;
- `clock`: `advance_common`;
- `code`: `identity`, `callable`, `share`, `hold`, `hold_send`, `prepare`;
- `columns`: `new`, `with_capacity`;
- `compiler`: `export_abi`;
- `core_decimal`: `add_digit`, `shift_right`, `shift_left`, `push_fixed64`, `push_zeros`;
- `core_ryu`: `shortest64`, `shortest32`, `shortest_narrow`, `decimal_quotient`, `parse_factor`, `decimal_power`;
- `hashbank`: `draft`, `seal`, `prepare`, `prepare_one`;
- `inline`: `lanes`;
- `log`: `new`;
- `mldsa65`: `verify`;
- `mlkem`: `public_from_bytes`;
- `places`: `link_bytes`, `pending_calls`;
- `posted`: `new`;
- `prof`: `enabled`, `word`, `mark`, `link`, `unit_state`, `count`, `memory_point`, `memory_cache`;
- `rc`: `new`;
- `runtime`: `measured_steps`;
- `shared`: `new`;
- `simd`: `madd_saturating_u8_i8`, `sad_u8`;
- `task`: `set`, `give_back`;
- `telemetry`: `dim`;
- `wait`: `set`.

**The value.** Every constant, manifest or computed, has a **static type**:
- a number, `bool`, `char`, `()` or `Capacity`;
- `String` or `FrozenBytes`;
- a tuple, an `Inline` array, or a record that is neither a resource nor scoped, whose every
  part has a static type;
- a type with cases, `Option` and `Result` included, whose every field has a static type, as in
  `Option[String]`.

A vector ([SEM-11](semantics.md#sem-11-vectors)) is no static type of its own, but a tuple, a
record, an `Inline` array or a type with cases may have vectors among its parts, under the rules of
**Vectors in constants** below. Any other type is refused here, at the type, and the refusal names
the part that is not static: a function value (an `fn` type or `StaticFn`), a `List`, a `Map`, a
view or a resource. A type with cases is refused for a field of any case, whichever case the value
is. `Bytes` is a `List[u8]`, and no `List` is static ([core](core.md)), so the static byte type is
`FrozenBytes`. The initialiser may build `List`, `Map` and `String` values while it runs. Of the
storage they own, only the bytes of each `String` and `FrozenBytes` in the value survive. No
constant, computed or manifest, has a type that holds a capability at any depth, such as
`Option[Dir]` or `(u64, Clock)`: it is refused at the type as
[CAP-1](capabilities.md#cap-1-authority-is-explicit), before its initialiser is checked.

**Vectors in constants.** A constant holds a vector only as a part, `Inline[Simd[T, n], k]`
included, and never alone: `const K: Simd[u32, 4] = ..` is refused at the type. A constant whose type
holds a vector is always a manifest constant.
- **Making one.** Each vector in the initialiser is `simd.splat(x)`, where `x` is a manifest
  constant expression, or is read from another constant that holds one, by name or by field. This
  `simd.splat` is the one call a manifest constant expression may make. Every other expression that
  gives a vector is refused there: `simd.from`, a vector operator, a function's result, an indexed
  element, and a splat of a computed value.
- **Reading one.** A body reads any part of the constant at run time. A constant that holds a
  vector itself may read it by name or by field. Any other constant may read any part of it, or
  call a function that does, as long as its own value holds no vector.

To name one vector, wrap it in a record, or call `simd.splat` where the vector is used.

**Static values.** Each `String` and `FrozenBytes` in a constant, at any depth, is a **static
value**. The toolchain stores its bytes once, in read-only static storage, the carrier a
literal of that type uses ([core](core.md)), and a run's own storage ends with the run. Each
read is the literal with the same bytes:
- a `String` reads as the string literal: static, capacity 0, allocating nothing and never
  charged, and `""` when it is empty;
- a `FrozenBytes` reads as the byte-string literal where `FrozenBytes` is expected: read-only
  static storage, allocating nothing and never charged.

There is no second representation: no program can tell a constant from the constant of the same
type and value that literals construct, by content, length, capacity, charge or code address.
Reading a constant allocates nothing. `K[i]`, for a constant `K` that is an `Inline` array and
any index, selects its element in read-only storage: it neither rebuilds nor copies the
array, and neither does a field of that element.
[MEM-34](budgets.md#mem-34-constant-budgets) defines admission under the defining package’s byte allowance; the compiler's limit on the static output of one constant is there too.
A `String`'s bytes are UTF-8 because the run built a `String`.

**Refusal.** An initialiser that reaches a refused body does not run. The checker
reports the body's refusal without adding a second refusal for the initialiser.
A computed constant is refused when its run fails
([FAIL-2](failure.md#fail-2-causes)), reaches a function on the closed list or a foreign
function, or exceeds its budget, its package's or a limit of the compiler (MEM-34). The refusal names
the constant, the cause (a failure's primary cause with its message, the closed-list or foreign
function, or the budget or limit it reached), and the chain of calls from the initialiser to the site, innermost first. The
primary site is the constant's name, or the `const` of an assertion. The secondary sites are
the expression or loop `limit` the run stopped at, `stopped_here`, then each call around it, `called_here`, and
each read of a constant whose own run it was, `read_here`. A failure or a spent budget inside a
core function is at the call from outside core. A call site the chain passes more than once
appears once, at its innermost place, and its label counts the calls. A refusal for the
package's `package_steps` follows a run that returned, so it has no such sites. An
initialiser that reaches a body refused already, or reads a constant whose initialiser does,
is not run: that body's refusal stands for the constant's.

**Cycles.** A constant that needs its own value is refused. For a manifest constant, that
means its constants reach itself. For a computed constant, it means its initialiser can
reach a read of the constant, through any function it can reach and any constant those
read. Reach is PROG-10's slot reach, so this refusal is decided before anything runs.

**Constants per type.** `const PLAN[T: codec]: U = e` takes type parameters with bounds, as a
generic function does ([LANG-12](#lang-12-generics)), and `U` and `e` may name them. The
declaration alone is checked once, for every `T` its bounds admit, whether or not anything reads
it. It has no value of its own and runs nothing.
- **Reading one.** `PLAN::[Order]` is its value for `Order`: the path, `::` and a type for every
  parameter, with no `( )`. A function cannot be read this way, and `PLAN::[Order]()` is refused.
- **Who may read one.** Only the initialiser of a constant, of an assertion or of another constant
  per type may. A function body reads the constant that holds the value, as in
  `const ORDERS: Plan = PLAN::[Order]`, so each per-type value a program holds has a declaration that
  names its type.
- **What it means.** `PLAN::[Order]` runs `e` with `T` as `Order` inside the run of the constant that
  names it, as a call to a function with no parameters would. So that constant is computed, its type
  must be static, and its run's steps count toward the budgets of the package that declares it,
  not of the package that declares `PLAN` ([MEM-34](budgets.md#mem-34-constant-budgets)). Two constants
  that name `PLAN::[Order]` run it twice.
- **Refusal.** When the whole initialiser is `PLAN::[Order]`, the primary site of a refusal is that
  expression, and the message names it.
- **Cycles.** A constant per type whose initialiser names itself, directly or through other constants
  per type, is refused where it is declared, whatever types it names them for. The refusal gives
  the path.

**Descriptions.** `description.of::[T]()` gives the representation `T` declares, as a
`description.Description`, in a constant and in an ordinary function alike. A description is a table
of nodes, and node 0 is `T`. `nodes(d)` counts them. A node, a field and a variant refer to others by
index, never by reference, so a recursive type refers back to its own node and a type used twice has
one node.
- `shape(d, node)` is what a node is: a `Leaf` with its `Scalar`, a container with the nodes it
  holds, a `Record` or a `TupleOf` with its `Rows` of fields, a `Sum` with its `Rows` of variants, or
  an `ArrayOf` with one item node and a count, whatever the count is.
- `field(d, row)` and `variant(d, row)` give the declared name, and for a field, its
  node and whether it has a default. Removed fields and variants have no rows.
  `name(d, node)` and `path(d, node)` give
  the declared name and the definition path
  ([SEM-10](semantics.md#sem-10-codecs)) of a node's type.
- A type with a `via` clause describes the representation its owner publishes. Its shape is
  `Opaque`, with a node for a closed representation. An opaque type without a closed
  representation gives `Opaque(representation: None)`. No description holds the type's own fields, and having a `codec` does not change that.
- A description gives no access to a value of `T`.

**Assertions.** A constant named `_`, `const _: T = e`, is an
**assertion**. Its initialiser is evaluated like any other constant's, manifest or computed,
and its value is kept nowhere. `_` names nothing, so a module may declare any number of
assertions, none of them can be read, and a `pub` assertion is refused. An assertion whose
run fails refuses the build, as any constant's failure does.

A **static string literal constant** has type `String` and its
`e` is a string literal or another static string literal constant, `const NAME: String = "hirsel"`. A
`String` constant whose `e` calls a function or names a computed constant is a
computed constant, above. Any other `e` is refused: never a concatenation or a byte
string. Each use of a static string literal constant is its literal,
under the literal's contract ([core](core.md)): static, allocating nothing and never
charged. Inside a tuple, a record or an `Inline` array, a manifest constant expression may hold
a string literal, a byte-string literal where `FrozenBytes` is expected, and a manifest constant
of either type, as in `const PAIR: (String, u64) = ("a", 1)`.

**Toolchain constants**. The constants of core module `target`, `os` and
`arch`, end at their type, by the core library's power to leave a declaration to the
implementation ([core](core.md)): the toolchain supplies each value from the build's target
([PROG-6](programs.md#prog-6-one-meaning)). They are the only constants of that kind, and a
constant without an initialiser anywhere else is refused. A constant **depends on `target`**
when its initialiser names a toolchain constant or a constant that depends on `target`, or,
for a computed constant, when a function its initialiser can reach does. Such a constant is
evaluated once for each target the `target` module names, reserved ones included. Each
evaluation of a computed one runs that target's retained code (PROG-10). A failure on any
target refuses the constant on every target, so the target never decides acceptance. Each
such refusal ends `, for target <triple>`, naming the first target that fails. The checker
evaluates no body for a manifest constant.

```hirsel
const WORDS: u64 = 64
const BYTES: u64 = WORDS * 8
```
```hirsel
const BIG: u8 = 200 + 100                                 // refused: LANG-20, Overflow
```
```hirsel
const NAME: String = "hirsel"
const TITLE: String = NAME
fn title() -> String { TITLE }
```
```hirsel
const PAIR: (String, u64) = ("a", 1)
```
```hirsel
fn square(n: u64) -> u64 { n * n }
const AREA: u64 = square(12)                              // computed: 144
const SIDES: u64 = 4                                      // manifest
```
```hirsel
fn fits(size: u64, limit: u64) {
    if size > limit { core.fail("record is larger than its cache budget") }
}
type Particle { x: f32, y: f32, z: f32, mass: f32 }
const _: () = fits(bytes[Particle], 16)                   // accepted: 16 is not over 16
```
```hirsel
fn grow(n: u8) -> u8 { n + 200 }
const BIG: u8 = grow(100)                                 // refused: LANG-20, Overflow in grow
```
```hirsel
fn fresh() -> u64 { let _ = unique.new(); 1 }
const ID: u64 = fresh()                                   // refused: LANG-20, unique.new is on the closed list
```
```hirsel
fn width() -> u64 { 4 }
fn pick(n: u64) -> u64 { if WIDE { n } else { 0 } }       // both arms retained: WIDE is computed
const WIDE: bool = width() > 2
```
```hirsel
fn label() -> String { let mut s = string.new(); string.push(mut s, "page-"); string.push(mut s, "\((64: u64))"); s }
const LABEL: String = label()                             // computed: reads as "page-64"
fn ramp() -> FrozenBytes {
    let mut b: Bytes = list.new()
    let mut i: u64 = 0
    while i < 4 { list.push(mut b, 1u8); i += 1 }
    bytebuf.freeze(take b)
}
const RAMP: FrozenBytes = ramp()                          // computed: reads as b"\x01\x01\x01\x01"
```
```hirsel
type Header { name: String, prefix: FrozenBytes, limit: u64 }
fn header(n: u64) -> Header {
    let name = "x-\(n)"
    let prefix = bytebuf.freeze(clone(string.as_bytes(name)))
    Header(name: take name, prefix: take prefix, limit: n)
}
fn build_headers() -> Inline[Header, 2] { [header(1), header(2)] }
const HEADERS: Inline[Header, 2] = build_headers()        // each name and prefix is static
fn limit(i: u64) -> u64 noalloc { HEADERS[i].limit }      // reads one row in place
```
```hirsel
fn note(n: u64) -> Option[String] { if n == 0 { None } else { Some("note \(n)") } }
const NOTE: Option[String] = note(7)                      // reads as Some("note 7"), static
```
```hirsel
fn raw() -> Bytes { list.new() }
const RAW: Bytes = raw()                                  // refused: LANG-20, a Bytes constant is never static
```
```text
type Order: plain { id: u64, total: u32 }
type Plan { row: u64, page: u64 }
fn plan(row: u64) -> Plan { Plan(row: row, page: 4096 / row) }
const PLAN[T: plain]: Plan = plan(bytes[T])
const ORDERS: Plan = PLAN::[Order]                        // computed: row 12, page 341
fn orders_per_page() -> u64 { ORDERS.page }
```
```text
const SIZE[T]: u64 = bytes[T]
fn size() -> u64 { SIZE::[u32] }                          // refused: LANG-20, only a constant's value reads it
```
```text
const DEPTH[T]: u64 = DEPTH::[Option[T]]                  // refused: LANG-20, DEPTH needs itself
```
```hirsel
type Lanes { v: Simd[u32, 4], n: u64 }
const THREES: Lanes = Lanes(v: simd.splat(3), n: 4)       // a vector as a part
fn threes() -> Simd[u32, 4] { THREES.v }
```
```hirsel
const ALONE: Simd[u32, 4] = simd.splat(3)                 // refused: LANG-20, `Simd[u32, 4]` is not static
```
```hirsel
type Lanes { v: Simd[u32, 4], n: u64 }
const THREES: Lanes = Lanes(v: simd.splat(3), n: 4)
const COUNT: u64 = THREES.n                               // its value holds no vector
```

### LANG-21: Operators

An operator applies to the operand types this table lists and to no other; anything else is
refused at the operator. A binary operator's operands have one type, except that a vector
shift takes a scalar count of its lane type. A compound assignment `a op= b` types as
`a op b` and installs the result ([OWN-12](ownership.md#own-12-assignment)).

| operators | operands | result |
|---|---|---|
| `+ - * /` | one integer type, or one float type | the operand type |
| `%` | one integer type | the operand type |
| `+% -% *%` | one integer type; the result wraps ([SEM-1](semantics.md#sem-1-integers)) | the operand type |
| unary `-` | a signed integer type, or a float type | the operand type |
| `& \| ^`, unary `~` | one integer type, or one integer vector type ([SEM-11](semantics.md#sem-11-vectors)) | the operand type |
| `<< >>` | an integer left operand and a count of its type ([SEM-1](semantics.md#sem-1-integers)), or a `Simd[T, n]` left operand with integer lanes and a count of type `T` (SEM-11) | the left type |
| unary `!`, `&&`, `\|\|` | `bool` | `bool` |
| `??` | an `Option[T]` or a `Result[T, E]`, and a `T` ([LANG-18](#lang-18-errors)) | `T` |
| `== !=` | one `key` type ([SEM-7](semantics.md#sem-7-equality-and-order)) | `bool` |
| `< <= > >=` | one float type (SEM-2), or one `ordered` type (SEM-7) | `bool` |
| index `a[i]` | `a` a `List[T]`, an `Inline[T, n]` or a `FixedSpan[T]`, or a view of one; `i` a `u8`, `u16`, `u32` or `u64` | a place of type `T` |

An integer or float parameter can stand for its family in the table when every member
admits the operation. Unary minus on an integer parameter is refused because unsigned
types are members. Binary operands of rigid numeric type must have the same parameter.
A float parameter admits `float.eq(a, b)` and `float.lt(a, b)`.

Indexing reads and assigns as [SEM-4](semantics.md#sem-4-lists),
[SEM-9](semantics.md#sem-9-inline-arrays) and [MEM-12](memory.md#mem-12-region-sequences)
say. An index of type `u8`, `u16` or `u32` is zero-extended to `u64` and indexes exactly as
that `u64` does, through parentheses; its type is the index expression's own, synthesised
with `u64` expected, so a branch, arm or call inside it is still checked against `u64`. A
signed, `char` or any other index is refused by LANG-11, and this is the only position that
converts an integer: an argument, a field, an operand or a shift count of a narrower type is
refused. No other type is indexable: an index or index assignment on `String`, `Text`, `Map`,
`SeqSpan`, `IndexedSpan` or any user type is refused here, at the index expression. A
string is read through `string.as_bytes` or `string.next_scalar`, and a map through
`map.get` and `map.insert`, whose results say what a missing key does.

```hirsel
type Node { next: u32 }
fn follow(nodes: List[Node], at: u32) -> u32 { nodes[nodes[at].next].next }
fn byte(b: Bytes, i: u8) -> u8 { b[(i)] }
```
```hirsel
fn at(xs: List[u64], i: i32) -> u64 { xs[i] }              // refused: LANG-11, at i: i32 is not u64
```
```hirsel
fn mix(h: u64, b: u8) -> u64 nofail { (h ^ int.widen(b)) *% 1099511628211 }   // wraps, never fails
```
```hirsel
fn scale(x: f64) -> f64 { x *% 2.0 }                       // refused: LANG-21, *% takes an integer
```
```hirsel
fn or_one(n: u64) -> u64 { n ?? 1 }                        // refused: LANG-21, n is no Option or Result
```
```hirsel
fn get(xs: List[u64], i: u32) -> Option[u64] { list.get(xs, i) }   // refused: LANG-11, at i: u32 is not u64
```

A **literal operand** is an unsuffixed number, or a unary `-` or `~`, a binary operator or
parentheses applied only to literal operands; it synthesises no type. It is evaluated when
the definition is checked, in the type it takes, by the rules of SEM-1 and SEM-2; a result
that does not fit, a zero divisor or any other failure is refused there
([LANG-3](syntax.md#lang-3-literals)). It therefore does nothing at run time and has no
place in the evaluation order, which stays left to right for every other operand. A binary operator
checks an operand that is not a literal operand first, and checks a literal operand against
that operand's type; of two operands that are not literal operands, the left is checked
first and gives the right its expected type. The operator's expected result can
supply an operand type that needs context. A closed scalar or view keeps its
type. When a left call's parameter types leave its generic result open, the right
operand can also supply a fixed type.
Evaluation still runs left to right. When both operands are literals, they take the
expected type for an operator whose result is its operand type, and LANG-11 refuses
them otherwise. So `1 + x`
and `(1 + 2) < x` type their literals from `x`, and `1 < 2` has no type.

A **constant operand** is a number, character or byte literal, with or without a suffix; a
constant, core's included, whose initialiser is a constant operand; `bytes[T]` of a type with
no parameter; or parentheses, an operator, `int.widen`, `int.narrow`, `char.to_u32` or a
`float` bit conversion applied only to constant operands. Nothing else is one: not a local, a
field or item, a block or branch, an ascription or any other call. An integer operation whose
operands are all constant operands and which is certain to fail is refused when the
definition is checked, even where no run reaches it (LANG-3, SEM-1). With any other
operand, as in `x / 0`, it is accepted and fails when it runs.

```hirsel
fn f(x: u8) -> bool { (1 + 2) < x && !(x == 7) }
fn bits(x: u8) -> u8 { x & ~8 }
```
```hirsel
const STEP: i8 = 100
fn local() -> i8 { let step = STEP; step + 100i8 }        // fails with Overflow when it runs
```
```hirsel
const STEP: i8 = 100
fn named() -> i8 { STEP + 100i8 }                         // refused: LANG-3, 200 does not fit i8
fn unreached(c: bool) -> i8 { if c && false { 1i8 / (STEP - STEP) } else { 0 } }   // refused: LANG-3, division by zero
```
```hirsel
fn f(a: bool, b: bool) -> bool { a + b }                  // refused: LANG-21, + on bool
```
```hirsel
fn f(x: u8, y: u16) -> u16 { x + y }                      // refused: LANG-21, mixed widths
```
```hirsel
fn first(s: String) -> u8 { s[0] }          // refused: LANG-21, use string.as_bytes or string.next_scalar
fn find(m: Map[u64, u64]) -> u64 { m[0] }   // refused: LANG-21, use map.get(m, 0)
fn put(mut m: Map[u64, u64]) { m[0] = 1 }   // refused: LANG-21, use map.insert
```
