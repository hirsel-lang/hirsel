# Hirsel primer

Hirsel is a systems language with value semantics, local mutation, and explicit
capabilities. New to Hirsel? Start with [First day](FIRST-DAY.md). CI checks
the `hirsel` blocks below; `// refused: RULE, why` marks a rejected line. Run
`hirsel explain OWN-7` for a rule, `hirsel explain --list` for all rules, and
`hirsel explain index` for the task map.

## 1. A first program

```hirsel run
pub fn main(out: Stdout) -> Result[(), WriteError] {
  let names: List[String] = ["ada", "grace"]
  let mut line = string.new()
  for n in names {
    string.push(mut line, n)
    string.push(mut line, " ")
  }
  string.push(mut line, "\(list.len(names))\n")
  stdout.write(out, line)
}
```

```text
ada grace 2
```

Outcome: success.

`List[String]` reserves two slots; without an expected type, the literal builds `Inline[String, 2]`.

`main` can write via `Stdout` and may wait at `stdout.write`.
It returns `Result[(), E]`: `Ok(())` exits 0, `Error(Exit(status: n))`
exits `n` silently (`0` and `101..103` map to 1), and other `Error(e)` values print
`error: ` and `e` on stderr and exit 1.

## 2. What is not there

Hirsel has no imports, methods, or traits.

- Call functions by module path (`list.push(mut xs, 1)`, `wal.append(..)`, `std.json.parse(..)`).
  An extension of a core module merges into the bare name, as in `list.sort`.
- A dotted name after a value reads a field.

```hirsel
fn count(xs: List[u64]) -> u64 { xs.len() }               // refused: PROG-2, no methods; use list.len(xs)
```

- A fresh local hides an outer binding until its scope ends; its initializer still
  reads the old one. Names bound by one pattern or header must be distinct:

```hirsel
fn f(x: u64) -> u64 { let x = x + 1; x }                  // f(4) is 5
```
```hirsel
fn f(x: u64, x: u64) -> u64 { x }                         // refused: LANG-7, x twice
```

- Generic bounds are fixed (16): `plain`, `shareable`, `send`, `cross`, `key`, `ordered`,
  `codec`, `inert`, `packed`, `streamable`, `readable`, `buildable`, `integer`, `float`,
  `byte_array`, and `noalloc_drop`. `codec` implies `readable` and `buildable`. No traits or operator overloading.
- Numbers never convert implicitly. `int.widen`, `int.narrow` and `int.try_narrow` change
  widths, `x + y` needs one type, and `+%`, `-%`, `*%` wrap on overflow instead of failing.
- The expected type resolves variants like `Some(x)`. `type SplitError = NoParts()`
  declares one nullary variant; without `()`, it aliases a type. Construct it as
  `NoParts()`.
- [`std.variants`](../core/std/api/variants.md) checks fieldless sums and inverts numeric encoders.

## 3. Types and local typing

```hirsel
type Point { x: i64, y: i64 }
type Shape = Circle(f64) | Rect(w: f64, h: f64)
fn area(s: Shape) -> f64 { match s { Circle(r) => 3.14 * r * r, Rect(w: w, h: h) => w * h } }
fn origin() -> Point { Point(x: 0, y: 0) }
```

A record constructor names every field. `take old with { y: old.y + 1 }` reads `old.y`,
consumes `old`, and moves its other fields. `match` is exhaustive. Top-level functions write
signatures. A call's expected result type can fix its type parameters before checking arguments
and reaches nested calls, including through `?`. Inference is local; unsuffixed literals need
an expected type:

```hirsel
fn total(xs: List[u64]) -> u64 {
  let mut t: u64 = 0
  for x in xs { t += x }
  t
}
fn empty() -> u64 { list.len((list.new() : List[u64])) }  // (e : T) ascribes in place
fn small(n: u64) -> u8 { option.unwrap(int.try_narrow(n)) }
```
```hirsel
fn f() -> u64 { let x = 7; x }                            // refused: LANG-11, 7 has no expected type
```
```hirsel
fn g() -> List[u64] { let xs = list.new(); xs }           // refused: LANG-12, xs needs List[u64]
```

A binding type or an ascription `(e : T)` fixes open type parameters.
On a direct call to a named generic function, `f::[T](x)` supplies every non-region
type argument in declaration order. Region arguments are inferred.

Tuples, records, and sequences compare lexicographically.

## 4. Kinds: the type decides who frees

A declaration fixes its values' representation once, and every use inherits it:

| kind | declared as | `let` | freed by |
|---|---|---|---|
| plain | `type` with only plain fields; scalars, `bool`, `char` | copies | nothing to free |
| own | `type` with a non-plain field; `String`, `List`, `Map`, `Box` | moves | its one owner leaving scope |
| region | `@compact(W) type`; `Text`, `FixedSpan`, `SeqSpan`, `IndexedSpan`, `SeqIndex` | copies the locator | its region closing |
| resource | `resource type`; `Sender`, `Task`, files | moves | its finalizer |
| counted | `Rc[T]` (task-local), `Arc[T]` (`send`) | moves | the last holder |
| scoped | `View[T]`, `Region`, `scoped fn`, `scoped type` | as its parts | never outlives its anchors |

```hirsel
type Point { x: i64, y: i64 }                             // plain
type Inbox { items: List[String] }                        // own
@compact(u32) type Name { text: Text, len: u32 }          // region
resource type Lease { id: u64 }                           // resource
  drop(l) {}
type Piece: shareable { text: String }                    // may sit in an Rc
scoped type Cursor { input: View[Bytes], at: u64 }        // holds a view
fn pair(take p: Piece) -> (Rc[Piece], Rc[Piece]) {
  let a = rc.new(take p)
  let b = rc.share(a)
  (take a, take b)
}
```
```hirsel
fn f(take s: String) -> String { let t = s; s }           // refused: OWN-5, s was moved
```

A counted payload is immutable except through `rc.with_unique` and `arc.with_unique`.
Scoped values cannot enter owned fields or collections, or outlive what they borrow.
Opaque scoped types can grant [permission for one call](COOKBOOK.md#8-authorization-with-proofs).

## 5. Views, `mut` and `take`

An unmarked list parameter reads a view. An unmarked number is copied.
Use `mut` for exclusive access during the call and `take` to transfer ownership.

```hirsel
fn len(xs: List[u64]) -> u64 { list.len(xs) }             // a view, for the call
fn add(mut xs: List[u64], x: u64) { list.push(mut xs, x) } // lent, for the call
fn eat(take xs: List[u64]) {}                             // owned by the callee
fn use_all(take xs: List[u64]) { let n = len(xs); add(mut xs, n); eat(take xs) }
```
```hirsel
fn eat(take xs: List[u64]) {}
fn f(take xs: List[u64]) { eat(xs) } // refused: OWN-7, needs take xs
fn add(mut xs: List[u64]) {}
fn g(mut xs: List[u64]) { add(xs) } // refused: OWN-7, needs mut xs
```

Pass fresh values bare. Repeat `bytes` and `steps` at calls. A view prevents
writes through its last reachable use. Here, save the length before clearing.

```hirsel
type Inbox { items: List[String] }
fn f(mut m: Inbox) -> u64 {
  let items = view m.items
  list.clear(mut m.items)                                 // refused: OWN-10, items is read below
  list.len(items)
}
```

A function returning a view names its anchor:
`fn first(xs: List[String]) -> Option[View[String]] in xs`.

Plain `fn` values capture nothing. `own fn` can own captures and `scoped fn` can
borrow them. A `scoped[view] fn` accepts only view captures from a scoped
closure, including captures of callbacks it uses; it also accepts plain and
owning callables. [Callable types](spec/language.md#lang-13-callables).

```hirsel
fn read_now(f: scoped[view] fn() -> u64) -> u64 { f() }
fn size(xs: List[u64]) -> u64 { read_now(fn() -> u64 { list.len(xs) }) }
```

### Building and reading text

Use `\(expression)` in a cooked string to format a value as text. Each expression has
its own type; write `\(7u16)`, not `\(7)`. Braces are ordinary text. Use `:02d` for
zero-padded decimal, `:016x` for zero-padded lowercase hex, `:.2f` for two decimal
places, and `:<N`, `:>N` or `:^N` to align text to N Unicode scalars.

```hirsel
fn endpoint(host: String, port: u16) -> String { "\(host):\(port)" }

fn stylesheet() -> String {
    #|.notice {
    #|    color: navy;
    #|}
    #|
}
```

An interpolated value owns its bytes. Passing the literal to `string.push` appends without
an intermediate string. Use `std.format.write` for buffered output and flush explicitly. `#|`
lines keep everything after the marker unescaped; the empty final marker adds a trailing newline.

When a child fails, walk the causes returned by `task.join` and use `"\(c.site)"` to
show where the child failed. A site renders as `file:line:column` or `unknown` when
the image has no source location.

Use `string.join` for a list of strings and `string.join_with` for a scoped producer.
`string.trim` and `string.rsplit_once` return views; `string.each_line` invokes a callback
per line. Use the protocol's writer to escape JSON, HTML, or URL components.

## 6. Errors and failures

Expected failures are `Result` values. `e?` returns the `Error` unchanged, so error types
must match exactly. On a field or a view parameter, `e?` reads the payload in place;
keeping or changing the payload copies it. `e ?? d` takes `d` when `e` is `None` or an `Error`;
`d` runs only then and can be `return`, `break` or `continue`. An owned `String` or list moves
with `take e ?? d`. `e ?=> m` converts the error on the way out:

```hirsel
type ReadError = Parse(ParseError) | Short(u64)
fn half(n: u64) -> Result[u64, ParseError] { if n % 2 == 0 { Ok(n / 2) } else { Error(OutOfRange) } }
fn read(n: u64) -> Result[u64, ReadError] { let h = half(n) ?=> Parse; Ok(h) }
fn mark(n: u64) -> Result[u64, ReadError] { Ok(half(n) ?=> |_| Short(n)) }
```
```hirsel
fn half(n: u64) -> Result[u64, ParseError] { Ok(n / 2) }
fn quarter(n: u64) -> Result[u64, ParseError] { half(n); Ok(0) }   // refused: LANG-18, unused Result
```

Discard a `Result` explicitly with `let _ = e`. A **failure** is not a value: integer
overflow, out-of-bounds indexing, `fail("msg")`, `option.unwrap(None)`, and a refused
allocation (`Capacity`) clean every scope and end the task. A failure in `main`'s task
exits 101 and prints the cause chain. `isolate(fn() -> R { .. })` returns
`Result[Result[R, Causes], Capacity]`: outer `Error` means cause-cell admission failed,
while a failure in the non-waiting closure returns `Ok(Error(causes))` without undoing
prior mutations.

## 7. Memory: `bound bytes`, `bound steps`, `bytes[T]`, `region`, `@compact`, `Inline`, and `Simd`

Every charged allocation counts against a logical byte limit (provider host buffers stay
outside unless specified). `bound bytes n { .. }` runs under sublimit `n` and returns
`Result[T, Capacity]`: `Error` means `n` was not admitted, while over-budget allocation inside
raises `Capacity` (caught by `isolate`). `bound steps n { .. }` caps back-edges and calls
(`bound steps <= n { .. }` clamps to the enclosing budget), returning `Result[T, OutOfTime]`.

`bytes[T]` gives `T`'s compile-time logical size under `charge-v1` for `const` and generic
code alongside `charge.*`. `region r { .. }` frees all at once on exit; no value naming `r`
may escape.

```hirsel
fn one(limit: u64) -> Result[u64, Capacity] {
  bound bytes limit { let xs: List[u64] = [1]; list.len(xs) }
}
fn width(s: String) -> u64 {
  region r { let t = text.copy_in(r, s); text.len(t) }
}
```

`@compact(W) type` declares region data: one contiguous blob with `W`-wide offsets, built in
place through `build_in`'s `Dest` or `build_stream_in`'s `Writer`, and immutable once
published. Its fields are scalars, `Text`, spans (`FixedSpan`, `SeqSpan`, `IndexedSpan`, `SeqIndex`,
read via `span.*`, `seq.*`, `indexed.*`), links, and other compact types (never own values):

```hirsel
@compact(u32) type Entry { id: u64, name: Text, scores: FixedSpan[u32] }
@compact(u32) type Bad { owner: String }                  // refused: MEM-9, compact type cannot hold an owned field
```
```hirsel
fn leak(s: String) -> u64 {
  let t = region r { text.copy_in(r, s) }                 // refused: MEM-7, t cannot escape region r
  text.len(t)
}
```

Fixed-size values and deterministic budgets avoid heap traffic on hot paths:

- `Inline[T, N]` is a fixed-length inline array of `N` elements (plain when `T` is plain,
  own when `T` is own), indexed with `u64` and zero heap allocation.
- `Simd[T, N]` is a 16- or 32-byte plain vector of integer or float lanes (valid in locals,
  parameters, results, and struct fields), operated on through `simd.*`, `list.lanes`, and
  `inline.lanes` with target-independent semantics.
- `bytes[T]` can size a region allocation or help choose a byte budget.

[Budget and layout rules](spec/budgets.md) · [SIMD recipes](COOKBOOK.md#7-high-throughput-loops-inlinet-n-simdt-n-bytest-and-bound-steps)

## 8. Capabilities, suspension, and units

Access files, clocks, `Secret[T]` values, and network through explicit
[capabilities](spec/capabilities.md) (`HIRSEL_RECORD_MODE=sealed` seals secrets during recording).
Pass `host.read_only(d)` to narrow a `Dir`. Grant `main`'s parameters with `--grant`/`--dir`
or [`Program.grants`](spec/hdata.md#program) in `hirsel.hdata`. `Args` needs no grant flag.

```hirsel
fn stamp(c: Clock) -> u64 nowait { host.mono_ns(c) }
```
```hirsel
fn stamp() -> u64 { host.mono_ns() }                      // refused: CAP-1, missing Clock argument
```

The compiler infers suspension. Require `fn() -> u64 nowait` to forbid waiting,
`nofail` to forbid runtime failures, and `noalloc` to forbid allocation
([reserve first and handle a full list](COOKBOOK.md#append-without-allocating)).

Waits may observe cancellation. `task.spawn` runs a worker with `send`
inputs, and `task.cancel_join` cancels and joins it. Use `task.spawn_unit` with
`cross` payloads for isolated work, and `Shared[T]` (`T: shareable + cross`) for
immutable values between units:

| Crossing type | Behavior across units |
| --- | --- |
| `Bytes`, `String`, `List[T]` with `T: cross` | The receiving unit pays for live contents recursively, including strings inside a list |
| `Shared[Bytes]` / `Shared[T]` (`T: shareable + cross`) | Zero-copy holder charged to its home unit |
| Whole plain TCP `Socket` / `Listener` and whole `UdpSocket` | Movable across units |
| `ReadHalf` / `WriteHalf`, TLS, or virtual `Net` (`provide.net`) sockets/listeners | Refused with `UnitSocket` ([FAIL-15](spec/failure.md#fail-15-run-stops)) |

```hirsel
fn unit_len(take xs: List[String]) -> u64 { list.len(xs) }

fn run_helper(tasks: Tasks, take xs: List[String]) -> Result[Task[u64], (Capacity, List[String])] {
  task.try_spawn_unit(tasks, bytes 4096, take xs, unit_len)
}
```

On a capacity refusal `try_spawn_unit` returns the original list with the
error. On success each transferred list and string arrives with capacity
equal to its length. See `spec/tasks#conc-15-units`.

## 9. Tests and packages

A `@test` function takes only capabilities and returns `()` or `Result[(), E]`.
Each test has its own grants.

```hirsel
fn twice(n: u64) -> u64 { n + n }
@test
fn doubles() { assert(twice(21) == 42) }
@test
fn greets(out: Stdout) -> Result[(), WriteError] { stdout.write(out, "hi\n") }
```

`assert(cond)` fails with `Fail("assert")`. Return a callee's error with `?`
so the runner prints it. [Testing idioms](COOKBOOK.md#9-testing).

In `hirsel.hdata`, [`tests.grants`](spec/hdata.md#tests) gives `greets` its `[Stdout]`;
[`program.grants`](spec/hdata.md#program) takes `Some([Stdout])` for `main`:

```hdata
pkg_v1.Package(
    name: "local/app",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    sources: [("src/main.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(grants: Some([Stdout]))),
    tests: Some(Tests(sources: [("tests/tests.hirsel", "tests")], root_limit: Some(67108864), grants: [Stdout], runs: [])),
)
```

`local/*` names are workspace-only; published libraries use scoped names (`hirsel.ai/sqlite`), SemVer, `min_hirsel` (`"0.6.0"` encoding-7 floor, `"0.7.1"` for `v0.7.1-pre` registry publish; encoding 8 for drivers/providers), deterministic source globs (`("src/**/*.hirsel", "")`) with dependency SHA-256 roots in `hirsel.lock`, and `authority` ceilings checked by `hirsel audit`. Tests use `@test`, `@sim` (`hirsel sim`), `@rule`, and `@prove` (`hirsel prove`), plus `tests.refusals` ([PROG-4](spec/programs.md#refusal-cases)).

## 10. The loop

```sh
hirsel new app && cd app # scaffold
hirsel check --json # diagnostics
hirsel explain OWN-7 # rule help
hirsel fix && hirsel fmt . # safe fixes and format
hirsel test --list
hirsel test --exact local/app@1/tests/test_twice
hirsel sim && hirsel prove # simulation and proof obligations
hirsel run # prints Hello, Hirsel!
hirsel build --set build.root_limit=1048576 -o program # native binary (or --gpu)
```

Read rule IDs in top-level `diagnostics`. Use `hirsel help <command> --json`, `hirsel eval <expr>`, and `hirsel merge` for syntax-aware three-way merges ([CLI reference](spec/cli.md)).

### Find an existing operation

Search locally with `hirsel search json --local`, read signatures with
`hirsel inspect --std --module json --interface --filter "fn parse("`, and check
`hirsel explain index` or [capabilities](../core/std/CAPABILITIES.md).

### Places

`hirsel new notes --place` creates a Place (`compose()` in `app.hirsel`) with Store state and typed calls. Run `hirsel dev` (or `hirsel dev --gpu` for shaders) to serve it and refresh the browser SDK. Subscribe over `/hirsel` for live queries, feeds, and rooms ([live recipes](COOKBOOK.md#live-updates-from-store)).

[Places](PLACES.md) · [First day](FIRST-DAY.md) · [Cookbook](COOKBOOK.md)
