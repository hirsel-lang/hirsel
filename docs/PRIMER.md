# Hirsel primer

Hirsel is a systems language with value semantics, local mutation, and explicit
capabilities. CI checks the `hirsel` blocks below. A `// refused: RULE, why`
comment marks a line the compiler rejects. For the rule, run `hirsel explain OWN-7`
or discover all rule IDs with `hirsel explain --list`.

## 1. A first program

```hirsel run
pub fn main(out: Stdout) -> Result[(), WriteError] waits {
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

`List[String]` reserves two slots here. Without an expected type, the literal builds an `Inline[String, 2]`.

Every outside effect enters as a parameter: `main` writes only because it receives
`Stdout`. `main` may wait with or without the `waits` marker. It returns `Result[(), E]`:
`Ok(())` exits 0, `Error(Exit(status: n))` exits with status `n` without printing an error
value, and any other `Error(e)` exits 1 after writing `error: ` and `e` as Hirsel source on
stderr.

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

- Generic bounds are fixed: `plain`, `shareable`, `send`, `cross`, `key`, `ordered`, `codec`,
  `inert`, `packed`, `streamable`, `integer`, `float` and `noalloc_drop`. No traits or operator
  overloading.
- Numbers never convert implicitly. `int.widen`, `int.narrow` and `int.try_narrow` change
  widths, and `x + y` needs one type.
- The expected type resolves variants like `Some(x)`. `type SplitError = NoParts()`
  declares one nullary variant; without `()`, it aliases a type. Construct it as
  `NoParts()`.

## 3. Types and local typing

```hirsel
type Point { x: i64, y: i64 }
type Shape = Circle(f64) | Rect(w: f64, h: f64)
fn area(s: Shape) -> f64 { match s { Circle(r) => 3.14 * r * r, Rect(w: w, h: h) => w * h } }
fn origin() -> Point { Point(x: 0, y: 0) }
```

A record constructor names every field. `take old with { y: old.y + 1 }`
reads `old.y`, then consumes `old` and moves its other fields.
`match` is exhaustive. Top-level functions write their signatures. A call's expected result type
can fix its type parameters before its arguments are checked. Expected types reach
nested calls, including through `?`. Inference is local to the expression. Unsuffixed
literals need an expected type:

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

Use a binding type or an ascription `(e : T)` to fix open type parameters.
On a direct call to a named generic function, `f::[T](x)` supplies every non-region
type argument in declaration order. Region arguments are inferred.

Tuples, records, and sequences compare lexicographically.

## 4. Kinds: the type decides who frees

A declaration fixes its values' representation once, and every use inherits it:

| kind | declared as | `let` | freed by |
|---|---|---|---|
| plain | `type` with only plain fields; scalars, `bool`, `char` | copies | nothing to free |
| own | `type` with a non-plain field; `String`, `List`, `Map`, `Box` | moves | its one owner leaving scope |
| region | `@compact(W) type`; `Text`, `FixedSpan` | copies the locator | its region closing |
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

A parameter's mode states what the callee gets, and the call site repeats it:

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

Use `take` to move from a place. Pass fresh values bare. For a parameter
`bytes n: u64`, write `bytes e` at the call site; for `steps`, write `steps e`. A read-only view lasts to the end
of its `let` block, pattern arm or loop body, or its statement if temporary. It prevents
writes to the place while it lives.

```hirsel
type Inbox { items: List[String] }
fn f(mut m: Inbox) {
  let items = view m.items
  list.clear(mut m.items)                                 // refused: OWN-10, items view lasts to block end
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

An interpolated value owns its bytes. Passing the literal directly to `string.push`
appends without making an intermediate string. Use `std.format.write` for buffered output and flush explicitly. Each `#|` line preserves
everything after the marker without interpreting escapes; the empty final marker
above gives the stylesheet a trailing newline.

Use `string.join` for a list of strings and `string.join_with` for a scoped
producer. `string.trim` and `string.rsplit_once` return views. `string.each_line`
passes each line to a callback. Use the protocol's writer to escape JSON, HTML,
or URL components.

## 6. Errors and failures

Expected failures are `Result` values. `e?` returns the `Error` unchanged, so error types
must match exactly. `e ?=> m` converts the error on the way out:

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
exits 101 and prints the cause chain. `isolate(fn() -> R { .. })` catches a failure in a
non-waiting closure as `Ok(Error(causes))` without undoing prior mutations.

## 7. Memory: `bound bytes`, `bound steps`, `bytes[T]`, `region`, `@compact`, `Inline`, and `Simd`

Every charged program allocation counts against a logical byte limit (provider-side host
buffers stay outside the logical budget unless specified). `bound bytes n { .. }` runs its
body under a sublimit `n` and returns `Result[T, Capacity]`: `Error` means `n` itself could
not be admitted, while an over-budget allocation inside the body raises `Capacity` (caught
by `isolate`). `bound steps n { .. }` caps loop back-edges and calls independently of memory
and returns `Result[T, OutOfTime]`. `bytes[T]` evaluates at compile time to `T`'s logical
byte size under `charge-v1`, usable in `const` and generic code alongside `charge.*`
helpers. `region r { .. }` opens a region whose data frees all at once on exit; no value
naming `r` may escape.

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
published. Its fields are scalars, `Text`, spans, links, and other compact types — never own
values:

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

## 8. Capabilities, `waits`, and units

Files, directories, network, clocks, randomness, standard streams, environment variables,
secrets, credentials, foreign interfaces, child processes (`Exec`), and tasks are reached
only through capability parameters (full list in [capabilities](https://github.com/hirsel-lang/hirsel/blob/main/docs/spec/capabilities.md)).
A function holds exactly the authority it is passed, and no constant holds any. `main`'s
parameters are granted at launch with `--grant` and `--dir`, or listed in
[`Program.grants`](spec/hcfg.md#program) in `hirsel.hcfg`, for example
`program: Some(Program(grants: Some([Clock])))`.
`Args` comes from arguments after `--` and needs no grant flag.

```hirsel
fn stamp(c: Clock) -> u64 { host.mono_ns(c) }
```
```hirsel
fn stamp() -> u64 { host.mono_ns() }                      // refused: CAP-1, missing Clock argument
```

A function that calls a `waits` function declares `waits`. A function may also declare
`waits` as a conservative bound on its behavior. Program entry and finalizers have their
own rules. A waiting operation may observe cancellation. Tasks share nothing:
`task.spawn(tasks, bytes n, take payload, f)` moves a `send` payload into a new task, and
channels carry values between tasks. To isolate work into a separate **unit** (no shared
mutable memory, charging transferred `List`/`String` bytes to the helper's limit), use
`task.spawn_unit` with `cross` payload and result types. Use `Shared[T]` to share immutable
values between units:

| Crossing type | Behaviour across units |
| --- | --- |
| `Bytes`, `String`, `List[T: cross]` | Copied and charged to the receiving unit |
| `Shared[Bytes]` / `Shared[T]` | Live zero-copy holder; payload stays charged to its home unit ([replay note](recording.md#replay-of-a-run-with-helpers)) |
| Whole native plain TCP `Socket` / `Listener` | Movable across units |
| `ReadHalf` / `WriteHalf`, TLS, or virtual-provider sockets | Refused with `UnitSocket` ([FAIL-15](spec/failure.md#fail-15-run-stops)) |

```hirsel
fn unit_len(take xs: List[u64]) -> u64 { list.len(xs) }

fn run_helper(tasks: Tasks, take xs: List[u64]) -> Result[Task[u64], (Capacity, List[u64])] {
  task.spawn_unit(tasks, bytes 4096, take xs, unit_len)
}
```

## 9. Tests and packages

A `@test` function takes only capabilities and returns `Result[(), E]`.
Each test runs in its own process and receives its own grants.

```hirsel
fn twice(n: u64) -> u64 { n + n }
@test
fn doubles() -> Result[(), ()] { assert(twice(21) == 42); Ok(()) }
@test
fn greets(out: Stdout) -> Result[(), WriteError] waits { stdout.write(out, "hi\n") }
```

`assert(cond)` fails with `Fail("assert")`. Return a callee's error with `?`
so the runner prints it. [Testing idioms](COOKBOOK.md#9-testing).

In `hirsel.hcfg`, [`tests.grants`](spec/hcfg.md#tests) takes `[Stdout]` for
`greets`. Separately, [`program.grants`](spec/hcfg.md#program) takes
`Some([Stdout])` for a main function that needs it:

```hcfg
pkg_v1.Package(
    name: "local/app",
    version: "1.0.0",
    min_hirsel: "0.5.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(grants: Some([Stdout]))),
    tests: Some(Tests(sources: [("tests.hirsel", "tests")], root_limit: Some(67108864), grants: [Stdout], runs: [])),
)
```

`local/*` names are workspace-only; published libraries use scoped names such as `hirsel.ai/sqlite` with SemVer versions, SHA-256 content roots pinned in `hirsel.lock` v2, and per-dependency `authority` ceilings checked by `hirsel audit`. Each `sources` entry maps a file to a namespace. Test files call `pub` definitions by path, such as `main.twice(21)`.

To test that a dependent cannot misuse your API, list refusal cases in `tests.refusals`, such as `refusals: Some(["refusals/private-read.hirsel"])`. `hirsel test` checks each case as the one module of a dependent package, so it sees only your `pub` items, and the case passes when the check refuses exactly where its `// expect: refuse RULE at LINE:COL` lines say ([PROG-4](spec/programs.md#refusal-cases)).

## 10. The loop

```sh
hirsel new app && cd app
hirsel check --json
hirsel explain OWN-7
hirsel fix
hirsel fmt .
hirsel test
hirsel run
hirsel build --release --set build.root_limit=1048576 -o program
```

Read rule IDs and sites in the v2 envelope's top-level `diagnostics`. See
`hirsel help <command> --json` for options and the machine contract. Use
`hirsel eval <expr>` for a pure expression. [CLI reference](spec/cli.md).

### Find an existing operation

1. Run `hirsel docs search "<topic>" --json` to search the installed guides, rules,
   and symbol index; open a result with `hirsel docs show <ID>`. Read this primer
   with `hirsel docs show guide/primer`, or `hirsel explain primer` without the bundle.
2. Check signatures with `hirsel inspect --core --interface` or
   `hirsel inspect --std --interface --filter <text>`. Text, collections, codecs,
   HTTP, cryptography, and simulation already have library support.
   [Capability map](../core/std/CAPABILITIES.md).
3. Look in the [package registry](https://pkg.hirsel.ai/) before writing a new library.
   Use `hirsel add <package>@<version>` for a selected release and `hirsel audit` to
   review its authority. Run `hirsel inspect <alias> --interface` for its public API.

Use `hirsel search <query>` to find libraries and `hirsel info <target>` for details.

### Places

A Place has durable state and named entries. Use `hirsel new notes --place` to create
one and `hirsel dev` from the package directory to serve it locally. Declare deployment
policy in `hirsel.hcfg` under `deploy`. A `Places` capability admits calls to
configured places. `places.ensure_from(p, key, seed, parent_key, expected_source, at, request_id)`
accepts `Latest`, `Version(u64)`, `At(u64)`, or `Cut(CutId)` as the `ForkAt`
selector. Resolve a cut with `places.resolve_cut`.
[Place guide](PLACES.md) · [First day](FIRST-DAY.md) · [Cookbook](COOKBOOK.md)
