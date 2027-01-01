# Common Hirsel mistakes

Start with `hirsel check --json`. Follow the diagnostic's `next` command for
an example of the same error. Use `hirsel docs show essentials --outline`
to look up common calls in this toolchain.

## Imports and methods

Call `list.len(xs)`. Use qualified names directly. Look up
`hirsel docs show list.push` for parameter modes. The `core.list` part names
the declaring module. Code calls `list.push`. A call such as `std.json.parse`
requires the `std` dependency that `hirsel new` adds.

## List or Inline

If `LANG-11` reports `Inline` where a helper needs a `List`, give the
literal a target type at its binding. For example, `let xs: List[u64] = [1]`
builds the list right away. An unannotated fixed-size literal can infer
`Inline`. Check the expected and found types before changing the helper.

## Borrow, view, mut and take

To avoid copying a list, pass `xs` to a read parameter, `mut xs` to a
mutating one and `take xs` to a consuming one. Pass a fresh value directly.
An unmarked number is copied. A binding such as `let ys = xs` can move a
list. Use `let ys = view xs` to borrow it instead.

If the borrow checker refuses a write, finish reading the view first.
Often you only need a length or an index. See `guide/primer#5-views-mut-and-take`
and `hirsel explain OWN-10`.

## nowait

Hirsel infers whether a call may wait. There is no `waits` annotation to
propagate. A `nowait` function promises that calls, callbacks and cleanup
cannot suspend. Dropping a task handle can wait. Read the path in `LANG-8`
to find the first call you control.

A callback of type `fn() -> u64` may wait. Require `fn() -> u64 nowait`
only when the caller needs that guarantee. See
`guide/cookbook#let-the-callback-decide-whether-a-call-may-wait`.

## noalloc

Why did this allocate? A `nowait` call can grow a list. A `noalloc` body
rejects `list.push` even if the caller reserved space. For `plain` elements,
reserve before the call and check `list.push_within(mut xs, x)`. A full destination returns
`false`. Decide how to report that refusal. See `guide/cookbook#append-without-allocating`.

## noalloc_drop

Cleanup counts too. When generic code drops a value inside `noalloc`,
`[T: noalloc_drop]` requires cleanup that cannot allocate. This is a
computed bound. See `spec/ownership#own-4-bounds` and `spec/language#lang-8-signatures`.

## Send and cross

To pass a list to another task, move the owned list to the worker. A local
task requires `send` inputs and result. An isolated unit requires `cross`.
`List[T]` is `cross` when `T` is `cross`. A borrowed slice cannot cross the
boundary. Within a unit consider `Arc[T]` for shared data. Between units
see `Shared[T]` and `spec/tasks#conc-15-units`.

## Grant a capability

Pass the narrowest handle the helper needs. A path alone gives no file
access. For read-only work pass `host.read_only(d)`. Check `program.grants`,
`tests.grants` and per-test overrides separately. Use
`hirsel inspect --why-grant Stdout`. See `guide/capabilities`.

## Read or write a file

Looking for `read_text`? Use `std.file.read_string`, which appends to the
destination. For external input choose `std.file.read_string_bounded`
with a byte limit. To replace a whole file, see `hirsel docs show std.file.replace`.
Start with `guide/first-day#read-a-file`.

## Run a single test

Copy the full ID from `hirsel test --list` into `hirsel test --exact NAME`.
Check the count and selected name. Program grants and test grants are
separate. For the flag contract open `command/test#exact`.
