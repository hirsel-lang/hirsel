# Random programs

This package draws whole Hirsel programs, says what each one means, prints them as
Hirsel, C and Rust, and shrinks them. [`tree.hirsel`](tree.hirsel) is the program
tree: every construct is a typed node, and any node may sit inside any other that
takes its type. This includes maps, inline arrays and bare, owning and scoped
functions. The drawer tracks which captures a closure can move or borrow and
which resources remain for cleanup. For example, seed 35 of version 4 passes a
scoped function that builds a map alongside a mutable resource.

Under `sim`, each run shares the scheduler with another drawn run. A third
task runs the first program without catching its failure. The test checks both
transcripts and the causes that cross the task boundary on four schedules.

[`meaning.hirsel`](meaning.hirsel) gives each run its answer, its trace, the causes
of a failure in order and what was cleaned up. Its rules come from
[the specification](../../../docs/spec/index.md) and it never asks the compiler. When
the two disagree, fix the compiler or the specification.

[`kernel.hirsel`](kernel.hirsel) builds a loop body on the same typed tree
and supplies the lists as arguments. It combines signed and unsigned 8-, 16-
and 32-bit inputs with outputs up to 64 bits, including indexed stores, folds
and prefix scans. Accesses include reverse, strides of two through four, an
offset, table indices and 4×4 tiles. The block product multiplies complete
matrix pairs and leaves any partial tile untouched. The [differential
driver](../discovery/README.md#finding-slow-loops) runs, ranks and reduces
these programs.

[`cli`](cli/main.hirsel) builds the programs, runs them on every engine named and
compares each run with its meaning. It shrinks a program that disagrees and writes it
to `WORK/found`. `packed` ships each program as a recipe and links it with
`hirsel build --recipe`.

On `dev`, `release` and `packed` the driver also reads the memory record
(`HIRSEL_MEMORY_REPORT`), so a program that gives the right answer and keeps bytes
fails too. Half of the programs run again under a step limit: the limit has to stop
them and everything they own still has to be cleaned up. The kit needs its `prof`
program for this.

```sh
"$HIRSEL" build tools/perf/programs/cli --release --grant Exec=host -o DIR/programs
cp -r tools/perf/programs/saved DIR
cd DIR
./programs "$HIRSEL" work dev,release,packed,sim,wasm32,clang,gcc,rustc draw 0 64
./programs "$HIRSEL" work dev,release,packed,sim,wasm32 replay saved
```

`draw FROM COUNT MINUTES LEAST` stops after `MINUTES` and fails if it compared fewer
than `LEAST` programs. An engine that compares nothing, or fewer programs than it was
given, fails the run too. `show SEED` prints one program. `COMPILER` is an absolute
path.

`saved` holds programs that found a bug. Each starts with a `// want` line for every
run. To keep a new one, copy it from `WORK/found` once the line is what the
specification says.
