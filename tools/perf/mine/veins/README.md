# Veins

A vein is one thing the compiler or runtime does worse than a native compiler, found by comparing a
workload with its peer. Each has a directory named after the problem, such as
`x64-variable-rotate`, that holds three files. The first two have at most 30 logical
lines each. A formatted list of lane indices counts as one line. Blank lines and lines
that only close a call do not count.

- `main.hirsel`: ordinary Hirsel that shows the problem in one loop.
- `twin.c`: the same loop in C. It does the same work without giving the C compiler anything the
  Hirsel source lacks. A difference in checks is part of the vein only when the name says so.
- `baseline.hdata`: the measured ratios, the output at three sizes and the workloads. The
  `manifest_laws` tests fail for a vein without one.

Each origin has a `site`. Use `Some(Site(case_name: ..., function: ..., line: ...))`
only for a confirmed source location. Use `None` when the origin is known only at
workload level. Register the named hot-code signature in `../defect_probes.hirsel`.
An inconclusive signature stays unchecked. Peer parity alone never retires a vein.

Both take the number of iterations as their only argument and print one line that depends on every
iteration. The lines must be equal. Fold every byte of the final state in order, as in
`sum = sum * 31 + byte`: a plain sum, a mask of sign bits or `a + b` can agree when lanes are swapped,
and so can lanes that start out equal.

Buffer sizes and branch patterns are the same for every argument; only the number of iterations
changes. The instructions per iteration of each side are then the difference between two runs of
different length, without startup.

The first comment in `main.hirsel` names the workloads where the problem was found and says what a
native compiler does instead. It has no measurements, since they change with each toolchain.

`vein.hdata` is the manifest of every vein. To build one, copy it as `hirsel.hdata` beside a copy of
`main.hirsel` and run `hirsel build . --release --grant Args --grant Stdout -o vein`, with `--grant Tasks`
if `main` takes `Tasks` or the source includes `grants: Tasks`, and `--grant "Net=Connect 127.0.0.1/32 1-65535; Listen 127.0.0.1/32 0-65535"` if it
takes `Net`. Only a program with `Tasks` pays step charges in its loops. Build the twin
with `-O3 -ffp-contract=off`, and check that a twin with one lane or operand swapped prints another line.

One problem has one vein. When another workload meets it, add the workload's name to the comment.
