# Random programs

This package draws whole Hirsel programs, says what each one means, prints them as
Hirsel, C and Rust, and shrinks them. [`tree.hirsel`](tree.hirsel) is the program
tree: every construct is a typed node, and any node may sit inside any other that
takes its type.

[`meaning.hirsel`](meaning.hirsel) gives each run its answer, its trace, the causes
of a failure in order and what was cleaned up. Its rules come from
[the specification](../../../docs/spec/index.md) and it never asks the compiler. When
the two disagree, fix the compiler or the specification.

[`cli`](cli/main.hirsel) builds the programs, runs them on every engine named and
compares each run with its meaning. It shrinks a program that disagrees and writes it
to `WORK/found`.

```sh
"$HIRSEL" build tools/perf/programs/cli --release --grant Exec=host -o DIR/programs
cp -r tools/perf/programs/saved DIR
cd DIR
./programs "$HIRSEL" work dev,release,sim,wasm32,clang,gcc,rustc draw 0 64
./programs "$HIRSEL" work dev,release,sim,wasm32 replay saved
```

`draw FROM COUNT MINUTES LEAST` stops after `MINUTES` and fails if it compared fewer
than `LEAST` programs. An engine that compares nothing, or fewer programs than it was
given, fails the run too. `show SEED` prints one program. `COMPILER` is an absolute
path.

`saved` holds programs that found a bug. Each starts with a `// want` line for every
run. To keep a new one, copy it from `WORK/found` once the line is what the
specification says.
