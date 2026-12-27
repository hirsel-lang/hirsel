# Veins

A vein is one thing the compiler or runtime does worse than a native compiler, found by comparing a
workload with its peer. Each has a directory named after the problem, such as
`x64-variable-rotate`, that holds two files of at most 30 lines:

- `main.hirsel`: ordinary Hirsel that shows the problem in one loop.
- `twin.c`: the same loop in C. It does the same work without giving the C compiler anything the
  Hirsel source lacks. A difference in checks is part of the vein only when the name says so.

Both take the number of iterations as their only argument and print one line that depends on every
iteration. The lines must be equal. Because the work grows with the argument, the instructions per
iteration of each side are the difference between two runs of different length, without startup.

The first comment in `main.hirsel` names the workloads where the problem was found and says what a
native compiler does instead. It has no measurements, since they change with each toolchain.

`vein.hdata` is the manifest of every vein. To build one, copy it as `hirsel.hdata` beside a copy of
`main.hirsel` and run `hirsel build . --release --grant Args --grant Stdout -o vein`. Build the twin
with `-O3`.

One problem has one vein. When another workload meets it, add the workload's name to the comment.
