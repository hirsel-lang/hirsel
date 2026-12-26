# Examples

Eight complete programs. Each runs with a root limit
of 1,048,576 bytes. **Output** is the exact text the program writes to standard output,
and **outcome** is how the run ends ([PROG-3](spec/programs.md#prog-3-entry)). Each refusal is an
edit of the program; the site is `line:column` in the edited program, at the start of the
token the rule names ([PROG-7](spec/diagnostics.md#prog-7-one-rule-one-site)). Examples are
informative; the rules they cite are normative. `?` never converts an error
([LANG-18](spec/language.md#lang-18-errors)), so each program converts with `put` and `match`. An allocation the current limit refuses
raises the failure `Capacity` ([MEM-21](spec/budgets.md#mem-21-admission)); programs 1, 3 and 8
catch it with `isolate` ([FAIL-16](spec/failure.md#fail-16-isolation)).

## 1. Bounded scratch in a region

A word is copied into a region inside a bound scope. With 64 bytes it fits: the `Text`
copy of `"hello"` charges 16 (8 count + 5 bytes, rounded up to 8), and the `Word` record is
an own value held inline in its slot
([MEM-13](spec/memory.md#mem-13-own-layout)), so it charges nothing. With 8 bytes the
`Text` copy is refused: it raises `Capacity`, the failure cleans the region and leaves the
bound scope, and `isolate` returns its causes.

```hirsel run
type AppError = Io(WriteError) | Mem(Capacity)
type Word[in r] { text: Text in r, len: u64 }

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

fn say(out: Stdout, label: String, n: u64) -> Result[(), AppError] waits {
  let mut buf = string.new()
  string.push(mut buf, label)
  string.push(mut buf, "\(n)")
  string.push(mut buf, "\n")
  put(out, buf)
}

fn requested(causes: Causes) -> u64 {
  for c in causes { match c.kind { Capacity(k) => return k.requested, Overflow | Bounds | Division | Unwrap | Fail(_) | Cancelled | OutOfTime(_) | Stack => {} } }
  0
}

fn word(r: Region, s: String) -> Word[in r] {
  Word(text: text.copy_in(r, s), len: string.byte_len(s))
}

fn measure(s: String, limit: u64) -> Result[u64, Capacity] {
  bound bytes limit {
    region r {
      let w = word(r, s)
      w.len
    }
  }
}

pub fn main(out: Stdout) -> Result[(), AppError] waits {
  match measure("hello", 64) { Ok(n) => say(out, "fits, length ", n)?, Error(c) => return Error(Mem(c)) }
  match isolate(fn() -> Result[u64, Capacity] { measure("hello", 8) }) {
    Ok(Ok(Ok(n))) => say(out, "fits, length ", n),
    Ok(Ok(Error(c))) => Error(Mem(c)),
    Ok(Error(causes)) => say(out, "refused, requested ", requested(causes)),
    Error(c) => Error(Mem(c)),
  }
}
```

Output:

```text
fits, length 5
refused, requested 16
```

Outcome: success.

Refused edits:

- Make the region block's value `w` instead of `w.len`: refused, LANG-11 at 29:7, the bound's
  body must be the `u64` that `measure` returns.
  <!-- hirsel-edit {"example":1,"line":29,"op":"replace","original":"      w.len","replacement":"      w","rule":"LANG-11","primary_line":29,"primary_column":7,"anchor":"w"} -->
- Drop the region from `Word`'s field (`type Word[in r] { text: Text, len: u64 }`): refused,
  MEM-6 at 2:19, a stored region field names its region.
  <!-- hirsel-edit {"example":1,"line":2,"op":"replace","original":"type Word[in r] { text: Text in r, len: u64 }","replacement":"type Word[in r] { text: Text, len: u64 }","rule":"MEM-6","primary_line":2,"primary_column":19,"anchor":"text"} -->

## 2. Expression tree in one compact blob

`1 + (2 + 3)` is written into a sized destination, children before parents, and evaluated
by following links. Each node is 9 bytes: a `u8` tag, then a `u64` or two `u32` links. The
puts land at offsets 0, 9, 18, 27 and 36, and the root is the last, at 36, so the tree
needs 45 bytes. In 32 bytes the fourth put (27 + 9 > 32) writes nothing and returns
`Overflow`. Each `Child` carries the destination's identity, and every put checks it.

```hirsel run
type AppError = Io(WriteError)
@compact(u32) type Expr = Num(u64) | Add(Link[Expr], Link[Expr])

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

fn say(out: Stdout, label: String, n: u64) -> Result[(), AppError] waits {
  let mut buf = string.new()
  string.push(mut buf, label)
  string.push(mut buf, "\(n)")
  string.push(mut buf, "\n")
  put(out, buf)
}

fn eval(e: Expr) -> u64 {
  match e { Num(n) => n, Add(a, b) => eval(a) + eval(b) }
}

fn write(mut d: Dest[Expr]) -> Result[Child[Expr], BuildError] {
  let two: Child[Expr] = dest.put(mut d, Num(2))?
  let three: Child[Expr] = dest.put(mut d, Num(3))?
  let sum: Child[Expr] = dest.put(mut d, Add(two, three))?
  let one: Child[Expr] = dest.put(mut d, Num(1))?
  dest.put(mut d, Add(one, sum))
}

fn run(n: u64) -> Result[u64, BuildError] {
  region r {
    let b = build_in(r, bytes n, fn(mut d: Dest[Expr]) -> Result[Child[Expr], BuildError] { write(mut d) })?
    Ok(eval(finish(take b)))
  }
}

pub fn main(out: Stdout) -> Result[(), AppError] waits {
  let v = match run(64) { Ok(w) => w, Error(_) => 0 }
  say(out, "value ", v)?
  match run(32) {
    Ok(w) => say(out, "value ", w),
    Error(Overflow()) => say(out, "overflow at ", 32),
  }
}
```

Output:

```text
value 6
overflow at 32
```

Outcome: success.

Refused edits:

- Bind a link as a value: replace `eval(a)` with `{ let k: Link[Expr] = a; eval(k) }`:
  refused, LANG-11 at 17:61, `a` is a view of the target, since a link is never a value
  (MEM-10).
  <!-- hirsel-edit {"example":2,"line":17,"op":"replace","original":"  match e { Num(n) => n, Add(a, b) => eval(a) + eval(b) }","replacement":"  match e { Num(n) => n, Add(a, b) => { let k: Link[Expr] = a; eval(k) } + eval(b) }","rule":"LANG-11","primary_line":17,"primary_column":61,"anchor":"a"} -->
- Add a variant `Str(String)` to `Expr`: refused, MEM-9 at 2:72, a compact type has no own
  field.
  <!-- hirsel-edit {"example":2,"line":2,"op":"replace","original":"@compact(u32) type Expr = Num(u64) | Add(Link[Expr], Link[Expr])","replacement":"@compact(u32) type Expr = Num(u64) | Add(Link[Expr], Link[Expr]) | Str(String)","rule":"MEM-9","primary_line":2,"primary_column":72,"anchor":"String"} -->

## 3. Tallying words, and a refused push

A push or an insertion whose growth is refused raises `Capacity`. In a 64-byte bound the
first push grows an empty `List[u64]` to 4 elements (32 bytes). The fifth push grows it to
8: the new 64 bytes are admitted before the old 32 are refunded, 32 + 64 > 64, so that
push raises `Capacity` with `requested` 64. The failure cleans `xs` and leaves the bound,
and `isolate` returns it as a value. `tally` bumps a word already present with
`map.update`, which returns `None` for an absent key, so only a new word allocates its key.

```hirsel run
type AppError = Io(WriteError)

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

fn say(out: Stdout, label: String, n: u64) -> Result[(), AppError] waits {
  let mut buf = string.new()
  string.push(mut buf, label)
  string.push(mut buf, "\(n)")
  string.push(mut buf, "\n")
  put(out, buf)
}

fn requested(causes: Causes) -> u64 {
  for c in causes { match c.kind { Capacity(k) => return k.requested, Overflow | Bounds | Division | Unwrap | Fail(_) | Cancelled | OutOfTime(_) | Stack => {} } }
  0
}

fn tally(ws: List[String]) -> Map[String, u64] {
  let mut m: Map[String, u64] = map.new()
  for w in ws {
    if map.update(mut m, w, fn(mut n: u64) { n += 1 }) == None {
      map.insert(mut m, string.from(w), 1)
    }
  }
  m
}

fn fill(limit: u64) -> Result[u64, Capacity] {
  bound bytes limit {
    let mut xs: List[u64] = list.new()
    let mut i: u64 = 0
    while i < 100 { list.push(mut xs, i); i += 1 }
    i
  }
}

fn first_refused(limit: u64) -> u64 {
  match isolate(fn() -> Result[u64, Capacity] { fill(limit) }) {
    Ok(Error(causes)) => requested(causes),
    Ok(Ok(_)) | Error(_) => 0,
  }
}

pub fn main(out: Stdout) -> Result[(), AppError] waits {
  let mut ws: List[String] = list.new()
  list.push(mut ws, "a")
  list.push(mut ws, "b")
  list.push(mut ws, "a")
  list.push(mut ws, "c")
  list.push(mut ws, "a")
  let m = tally(ws)
  say(out, "a ", match map.get(m, "a") { Some(v) => v, None => 0 })?
  say(out, "distinct ", map.len(m))?
  say(out, "first refused push requested ", first_refused(64))
}
```

Output:

```text
a 3
distinct 3
first refused push requested 64
```

Outcome: success.

Refused edits:

- Drop the `?` after `say(out, "distinct ", map.len(m))`: refused, LANG-18 at 55:3, an
  expression statement whose value is a `Result`.
  <!-- hirsel-edit {"example":3,"line":55,"op":"replace","original":"  say(out, \"distinct \", map.len(m))?","replacement":"  say(out, \"distinct \", map.len(m))","rule":"LANG-18","primary_line":55,"primary_column":3,"anchor":"say"} -->
- Grow `ws` while iterating it: insert `for w in ws { list.push(mut ws, "d") }` before `let m`:
  refused, OWN-10 at 53:27, `ws` is frozen by the loop.
  <!-- hirsel-edit {"example":3,"line":53,"op":"before","original":"  let m = tally(ws)","replacement":"  for w in ws { list.push(mut ws, \"d\") }","rule":"OWN-10","primary_line":53,"primary_column":27,"anchor":"mut"} -->

## 4. Pieces shared between a document and its undo list

Pieces are counted. The undo list shares the first piece, so `try_unwrap` cannot take it
and returns the handle.

```hirsel run
type AppError = Io(WriteError)
type Piece: shareable { text: String }

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

fn say(out: Stdout, label: String, n: u64) -> Result[(), AppError] waits {
  let mut buf = string.new()
  string.push(mut buf, label)
  string.push(mut buf, "\(n)")
  string.push(mut buf, "\n")
  put(out, buf)
}

fn piece(s: String) -> Rc[Piece] {
  rc.new(Piece(text: string.from(s)))
}

fn bytes_of(ps: List[Rc[Piece]]) -> u64 {
  let mut n: u64 = 0
  for p in ps { n += string.byte_len(p.text) }
  n
}

pub fn main(out: Stdout) -> Result[(), AppError] waits {
  let mut doc: List[Rc[Piece]] = list.new()
  list.push(mut doc, piece("hello"))
  let mut undo: List[Rc[Piece]] = list.new()
  for p in doc { list.push(mut undo, rc.share(p)) }
  list.push(mut doc, piece(", world"))
  say(out, "doc ", bytes_of(doc))?
  say(out, "undo ", bytes_of(undo))?
  let first = match list.pop(mut undo) { Some(take h) => h, None => return Ok(()) }
  match rc.try_unwrap(take first) {
    Ok(_) => put(out, "unique\n")?,
    Error(_) => put(out, "shared\n")?,
  }
  Ok(())
}
```

Output:

```text
doc 12
undo 5
shared
```

Outcome: success.

Refused edits:

- Insert `type Doc: send { pieces: List[Rc[Piece]] }` as line 3: refused, CONC-2 at 3:18,
  `pieces` holds an `Rc`, which is not `send`.
  <!-- hirsel-edit {"example":4,"line":3,"op":"before","original":"","replacement":"type Doc: send { pieces: List[Rc[Piece]] }","rule":"CONC-2","primary_line":3,"primary_column":18,"anchor":"pieces"} -->
- Use `first` after `try_unwrap`: insert `let again = rc.share(first)` before the last
  `Ok(())`: refused, OWN-5 at 39:24, `first` was moved.
  <!-- hirsel-edit {"example":4,"line":39,"op":"before","original":"  Ok(())","replacement":"  let again = rc.share(first)","rule":"OWN-5","primary_line":39,"primary_column":24,"anchor":"first"} -->

## 5. Cleanup order and fallible close

`Step` is a resource that holds its `Stdout` as a field; its finalizer reports its name and
may call waiting operations. `close` ends a step without its finalizer. Values are cleaned
in reverse order on every exit edge; the second call fails after two steps exist, so they
are dropped before the failure reaches the run.

```hirsel run
type AppError = Io(WriteError) | Mem(Capacity)

resource type Step { name: String, out: Stdout }
  drop(s) { let _ = stdout.write(s.out, "drop "); let _ = stdout.write(s.out, s.name) }

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

fn step(out: Stdout, take name: String) -> Result[Step, AppError] {
  match Step(name: take name, out: out) { Ok(take s) => Ok(take s), Error((c, _)) => Error(Mem(c)) }
}

fn close(take s: Step) -> Result[(), AppError] waits {
  let Step(name: n, out: o) = take s
  put(o, "close ")?
  put(o, n)
}

fn steps(out: Stdout, fail_at: u64) -> Result[(), AppError] waits {
  let a = step(out, "a\n")?
  let b = step(out, "b\n")?
  if fail_at == 2 { fail("stop") }
  let c = step(out, "c\n")?
  close(take c)?
  Ok(())
}

pub fn main(out: Stdout) -> Result[(), AppError] waits {
  steps(out, 0)?
  steps(out, 2)
}
```

Output:

```text
close c
drop b
drop a
drop b
drop a
```

Outcome: failure, primary cause `Fail("stop")` at 23:21; the first call printed its three
lines, the second dropped `b` then `a` before the failure ended the run.

Refused edits:

- Close `c` twice: repeat the line `close(take c)?`: refused, OWN-5 at 26:9, `c` was
  moved.
  <!-- hirsel-edit {"example":5,"line":26,"op":"before","original":"  Ok(())","replacement":"  close(take c)?","rule":"OWN-5","primary_line":26,"primary_column":9,"anchor":"take"} -->
- Use `?` in the finalizer: `drop(s) { stdout.write(s.out, s.name)? }`: refused, FAIL-11 at
  4:40, no `?` in a finalizer.
  <!-- hirsel-edit {"example":5,"line":4,"op":"replace","original":"  drop(s) { let _ = stdout.write(s.out, \"drop \"); let _ = stdout.write(s.out, s.name) }","replacement":"  drop(s) { stdout.write(s.out, s.name)? }","rule":"FAIL-11","primary_line":4,"primary_column":40,"anchor":"?"} -->

## 6. Three tasks with bounded channels

A source sends 1 to 5 through a channel of two slots, a second task squares them into
another, and `main` sums what arrives. The endpoints travel as spawn payloads. Each task's
last sender closes its channel when the task is cleaned, which ends the next loop. The
output does not depend on the schedule.

```hirsel run
type AppError = Io(WriteError) | Join(JoinError)
type Ends: send { input: Receiver[u64], output: Sender[u64] }

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

fn say(out: Stdout, label: String, n: u64) -> Result[(), AppError] waits {
  let mut buf = string.new()
  string.push(mut buf, label)
  string.push(mut buf, "\(n)")
  string.push(mut buf, "\n")
  put(out, buf)
}

fn joined(take h: Task[u64]) -> Result[u64, AppError] waits {
  match task.join(take h) { Ok(r) => Ok(r), Error(take e) => Error(Join(take e)) }
}

fn source(take tx: Sender[u64]) -> u64 waits {
  let mut i: u64 = 1
  while i <= 5 {
    match channel.send(tx, i) { Ok(()) => { i += 1 }, Error(_) => break }
  }
  i - 1
}

fn square(take e: Ends) -> u64 waits {
  let mut n: u64 = 0
  while let Ok(x) = channel.receive(e.input) {
    match channel.send(e.output, x * x) { Ok(()) => { n += 1 }, Error(_) => break }
  }
  n
}

pub fn main(out: Stdout, tasks: Tasks) -> Result[(), AppError] waits {
  let (tx1, rx1): (Sender[u64], Receiver[u64]) = channel.new(2)
  let (tx2, rx2): (Sender[u64], Receiver[u64]) = channel.new(2)
  let src = task.spawn(tasks, bytes 4096, take tx1, source)
  let ends = Ends(input: take rx1, output: take tx2)
  let sq = task.spawn(tasks, bytes 4096, take ends, square)
  let mut total: u64 = 0
  while let Ok(y) = channel.receive(rx2) { total += y }
  say(out, "sent ", joined(take src)?)?
  say(out, "squared ", joined(take sq)?)?
  say(out, "total ", total)
}
```

Output:

```text
sent 5
squared 5
total 55
```

Outcome: success.

Refused edits:

- Receive from `rx1` after it moved into `ends`: insert `let _ = channel.receive(rx1)`
  before `let mut total`: refused, OWN-5 at 42:27, `rx1` was moved.
  <!-- hirsel-edit {"example":6,"line":42,"op":"before","original":"  let mut total: u64 = 0","replacement":"  let _ = channel.receive(rx1)","rule":"OWN-5","primary_line":42,"primary_column":27,"anchor":"rx1"} -->
- Give `Ends` a field `seen: Rc[u64]`: refused, CONC-2 at 2:62, `seen` holds an `Rc`, which
  is not `send`.
  <!-- hirsel-edit {"example":6,"line":2,"op":"replace","original":"type Ends: send { input: Receiver[u64], output: Sender[u64] }","replacement":"type Ends: send { input: Receiver[u64], output: Sender[u64], seen: Rc[u64] }","rule":"CONC-2","primary_line":2,"primary_column":62,"anchor":"seen"} -->

## 7. A child's failure is a value at join

The child adds two `u8` values of 200 and fails with `Overflow`. Its cleanup runs in the
child; the joiner receives `Failed` with the cause chain as an error value and carries on.

```hirsel run
type AppError = Io(WriteError)

fn sum(take xs: List[u8]) -> u8 {
  let mut t: u8 = 0
  for x in xs { t += x }
  t
}

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

pub fn main(out: Stdout, tasks: Tasks) -> Result[(), AppError] waits {
  let mut xs: List[u8] = list.new()
  list.fill(mut xs, 2, 200)
  let h = task.spawn(tasks, bytes 4096, take xs, sum)
  match task.join(take h) {
    Ok(_) => put(out, "sum fits\n")?,
    Error(Failed(take causes)) => {
      for c in causes {
        match c.kind { Overflow => put(out, "child failed: Overflow\n")?, Bounds | Division | Unwrap | Fail(_) | Cancelled | Capacity(_) | OutOfTime(_) | Stack => put(out, "child failed\n")? }
      }
    }
    Error(Cancelled(_)) => put(out, "child cancelled\n")?,
  }
  Ok(())
}
```

Output:

```text
child failed: Overflow
```

Outcome: success. The child's cause is `Overflow` (SEM-1) at the `+=` in `t += x`, 5:19.

Refused edits:

- Use `xs` after the spawn: insert `let n = list.len(xs)` before `match task.join`:
  refused, OWN-5 at 17:20, `xs` was moved.
  <!-- hirsel-edit {"example":7,"line":17,"op":"before","original":"  match task.join(take h) {","replacement":"  let n = list.len(xs)","rule":"OWN-5","primary_line":17,"primary_column":20,"anchor":"xs"} -->
- Pass `xs` to the spawn without `take`: refused, OWN-7 at 16:41, a `take` parameter needs
  `take xs` for a place.
  <!-- hirsel-edit {"example":7,"line":16,"op":"replace","original":"  let h = task.spawn(tasks, bytes 4096, take xs, sum)","replacement":"  let h = task.spawn(tasks, bytes 4096, xs, sum)","rule":"OWN-7","primary_line":16,"primary_column":41,"anchor":"xs"} -->

## 8. A JSON document written in place

A small subset of JSON is parsed straight into one blob. It is not a JSON parser: it
accepts `null`, `true`, `false`, `u64` integers written as `0` or a nonzero digit and more
digits, strings without escapes, and arrays, with no spaces. Objects, escapes, signs,
fractions and exponents are refused, and so are a backslash or a byte below `0x20` in a
string, a leading zero, a number above `2^64 − 1` and a comma before `]`. Number spellings
are not kept. A first pass over the input, which can be read twice, checks all of this and
computes the exact size, returning the first bad position; it compares keyword bytes
without slicing, so a string may start with any scalar. `build_stream_in` admits that size
once, and a second pass writes each value at its final offset, with no staging copy, each
string in one write. Arrays are `IndexedSpan`s, so `indexed.get` is one load, and `total`
walks the document. For `n` input bytes the size is at most `(13n + 5) / 2`, so `size`'s
`+` cannot overflow for an input a run can hold.

Charges, by hand, for `[12,"ab",[true,30],[]]` with `W = u32`: a tag is 1 byte, `Num` 1 + 8
= 9, `Str("ab")` 1 + 4 + 2 = 7, `true` 1, and an array 1 + 4 (count) + 4 (byte length) + its
elements + 4 per element for its table. So `[true,30]` is 9 + 1 + 9 + 8 = 27, `[]` is 9, and
the root 9 + (9 + 7 + 27 + 9) + 16 = 77, the sum `size` computes. The region allocation
charges 80, 77 rounded up to 8. The parse charges only that allocation: the input is a
static literal and the callbacks are scoped. `main`'s task and `say`'s buffers have their
usual separate charges. Inside `bound bytes 72` the admission is refused with
`requested` 80 before the writer runs; the failure `Capacity` leaves the region and the
bound, and `isolate` returns it. With a guessed `bytes 4096` instead, `finish_trim`
would refund 4016 at publication and keep 80.

```hirsel run
type AppError = Io(WriteError) | Build(BuildError) | Syntax(u64)
@compact(u32) type Json = Null | False | True | Num(u64) | Str(Text) | Arr(IndexedSpan[Json])

fn put(out: Stdout, s: String) -> Result[(), AppError] waits {
  match stdout.write(out, s) { Ok(()) => Ok(()), Error(e) => Error(Io(e)) }
}

fn say(out: Stdout, label: String, n: u64) -> Result[(), AppError] waits {
  let mut buf = string.new()
  string.push(mut buf, label)
  string.push(mut buf, "\(n)")
  string.push(mut buf, "\n")
  put(out, buf)
}

fn requested(causes: Causes) -> u64 {
  for c in causes { match c.kind { Capacity(k) => return k.requested, Overflow | Bounds | Division | Unwrap | Fail(_) | Cancelled | OutOfTime(_) | Stack => {} } }
  0
}

fn at(s: String, i: u64) -> u8 {
  let b = string.as_bytes(s)
  if i < list.len(b) { b[i] } else { 0 }
}

fn is(s: String, i: u64, w: String) -> bool {
  let a = string.as_bytes(s)
  let b = string.as_bytes(w)
  if i + list.len(b) > list.len(a) { return false }
  for k in 0..list.len(b) { if a[i + k] != b[k] { return false } }
  true
}

fn digit(c: u8) -> bool { c >= b'0' && c <= b'9' }

fn size(s: String, mut i: u64) -> Result[u64, u64] {
  if is(s, i, "null") || is(s, i, "true") { i += 4; Ok(1) }
  else if is(s, i, "false") { i += 5; Ok(1) }
  else if at(s, i) == b'0' { i += 1; if digit(at(s, i)) { Error(i) } else { Ok(9) } }
  else if digit(at(s, i)) {
    let max: u64 = 18446744073709551615
    let mut v: u64 = 0
    while digit(at(s, i)) {
      let d: u64 = int.widen(at(s, i) - b'0')
      if v > (max - d) / 10 { return Error(i) }
      v = v * 10 + d
      i += 1
    }
    Ok(9)
  } else if at(s, i) == b'"' {
    let start = i + 1
    i = start
    while at(s, i) != b'"' { if at(s, i) == b'\\' || at(s, i) < 0x20 { return Error(i) }; i += 1 }
    i += 1
    Ok(5 + (i - 1 - start))
  } else if at(s, i) == b'[' {
    i += 1
    let mut n: u64 = 9
    if at(s, i) == b']' { i += 1; return Ok(n) }
    loop {
      n += size(s, mut i)? + 4
      if at(s, i) == b']' { i += 1; return Ok(n) }
      if at(s, i) != b',' { return Error(i) }
      i += 1
    }
  } else { Error(i) }
}

fn value[in r](s: String, mut i: u64, take w: Writer[Json, in r]) -> Result[Child[Json], BuildError] {
  if is(s, i, "null") { i += 4; emit(take w, Null) }
  else if is(s, i, "true") { i += 4; emit(take w, True) }
  else if is(s, i, "false") { i += 5; emit(take w, False) }
  else if digit(at(s, i)) {
    let mut v: u64 = 0
    while digit(at(s, i)) { v = v * 10 + int.widen(at(s, i) - b'0'); i += 1 }
    emit(take w, Num(v))
  } else if at(s, i) == b'"' {
    let start = i + 1
    i = start
    while at(s, i) != b'"' { i += 1 }
    i += 1
    emit(take w, Str(string.slice(s, start, i - 1)))
  } else {
    i += 1
    emit(take w, Arr(emit(fn(take xs: Writer[IndexedSpan[Json], in r]) -> Result[Child[IndexedSpan[Json]], BuildError] {
      while at(s, i) != b']' {
        writer.append(mut xs, fn(take x: Writer[Json, in r]) -> Result[Child[Json], BuildError] { value(s, mut i, take x) })?
        if at(s, i) == b',' { i += 1 }
      }
      i += 1
      writer.close(take xs)
    })))
  }
}

fn parse(r: Region, s: String) -> Result[Json in r, AppError] {
  let mut i: u64 = 0
  let n = match size(s, mut i) { Ok(n) => n, Error(p) => return Error(Syntax(p)) }
  if i != string.byte_len(s) { return Error(Syntax(i)) }
  let mut j: u64 = 0
  match build_stream_in(r, bytes n, fn(take w: Writer[Json, in r]) -> Result[Child[Json], BuildError] { value(s, mut j, take w) }) {
    Ok(take b) => Ok(finish(take b)),
    Error(e) => Error(Build(e)),
  }
}

fn total(j: Json) -> u64 {
  match j { Num(v) => v, Arr(xs) => { let mut t: u64 = 0; for x in xs { t += total(x) }; t }, Null | False | True | Str(_) => 0 }
}

fn needs(s: String, limit: u64) -> u64 {
  match isolate(fn() -> Result[u64, Capacity] {
    bound bytes limit { region r { let _ = parse(r, s); 0 } }
  }) {
    Ok(Error(causes)) => requested(causes),
    Ok(Ok(_)) | Error(_) => 0,
  }
}

pub fn main(out: Stdout) -> Result[(), AppError] waits {
  let input = "[12,\"ab\",[true,30],[]]"
  region r {
    let doc = parse(r, input)?
    say(out, "sum ", total(doc))?
    match doc {
      Arr(xs) => {
        say(out, "items ", seq.len(xs))?
        match indexed.get(xs, 1) {
          Some(Str(t)) => { put(out, "item 1 ")?; put(out, text.as_string(t))?; put(out, "\n")? },
          Some(Null | False | True | Num(_) | Arr(_)) | None => {},
        }
      },
      Null | False | True | Num(_) | Str(_) => {},
    }
  }
  say(out, "needs ", needs(input, 72))
}
```

Output:

```text
sum 42
items 4
item 1 ab
needs 80
```

Outcome: success.

Refused edits:

- Replace `writer.append(..)?` on line 87 with `let _ = writer.append(..)`: refused, MEM-4 at
  87:17, a writer call's result is propagated or returned.
  <!-- hirsel-edit {"example":8,"line":87,"op":"replace","original":"        writer.append(mut xs, fn(take x: Writer[Json, in r]) -> Result[Child[Json], BuildError] { value(s, mut i, take x) })?","replacement":"        let _ = writer.append(mut xs, fn(take x: Writer[Json, in r]) -> Result[Child[Json], BuildError] { value(s, mut i, take x) })","rule":"MEM-4","primary_line":87,"primary_column":17,"anchor":"writer"} -->
- Add a variant `Ref(Link[Json])` to `Json`: refused, LANG-12 at 101:37, `Json` is no longer
  `streamable`.
  <!-- hirsel-edit {"example":8,"line":2,"op":"replace","original":"@compact(u32) type Json = Null | False | True | Num(u64) | Str(Text) | Arr(IndexedSpan[Json])","replacement":"@compact(u32) type Json = Null | False | True | Num(u64) | Str(Text) | Arr(IndexedSpan[Json]) | Ref(Link[Json])","rule":"LANG-12","primary_line":101,"primary_column":37,"anchor":"fn"} -->
