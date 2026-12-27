# A CDCL SAT solver (`sat`)

Solves the same formulas with a Hirsel port of the MiniSat 2.2 core solver and with MiniSat itself.
The port makes the same decisions, finds the same conflicts and learns the same clauses in the same
order, so both sides do equal work and the ratio is a ratio of code.

## Rows

`hirsel generate FAMILY PARAMETERS` writes each formula as DIMACS from a fixed seed.

| Row | Formula | Answer |
|---|---|---|
| `small-random` | Random 3-SAT, 120 variables | UNSAT |
| `small-pigeonhole` | 7 pigeons in 6 holes | UNSAT |
| `small-multiplier` | `a * b != b * a` with 4-bit multipliers | UNSAT |
| `random-unsat` | Random 3-SAT near the threshold, 200 variables | UNSAT |
| `random-sat` | Random 3-SAT near the threshold, 250 variables | SAT |
| `pigeonhole` | 9 pigeons in 8 holes | UNSAT |
| `multiplier` | `a * b != b * a` with 6-bit multipliers | UNSAT |
| `colouring` | A random graph of 150 nodes and 660 edges in 4 colours | UNSAT |
| `planning-sat` | A 12-step program for a two-register machine that ends where a random 12-step one does | SAT |
| `planning-unsat` | A 10-step program that ends where a random 14-step one does | UNSAT |

The `small` rows keep the solver's live data in the L2 cache and solve the formula 60 times with a
new solver each time.

## Equal work

`setup` solves each formula once with both engines and stops unless these agree: the answer, the
counts of restarts, conflicts, decisions, propagations, learnt literals before and after
minimization and removed clauses, and a digest of the final solver state. The digest covers the
clause arena, every watch list in order, the trail, the activities bit for bit and the variable
heap. The models must be the same bytes, and a checker that shares no code with the solver tests
each model against the formula. Every timed sample compares the counts and the digest again.

The timed part starts with the parsed formula in memory. It covers adding the variables and
clauses, the first simplification and the search. Reading, parsing, the digest and output are
outside it.

## Peer

`third_party/minisat` holds the core solver of
[MiniSat](https://github.com/niklasso/minisat) at `37dc6c67e2af26379d88ce349eb9c4c6160e8543`,
under the MIT licence in its `LICENSE`, which also covers the port. It is built with
`g++ -std=gnu++98 -O3 -DNDEBUG` and the two `__STDC_*_MACROS` definitions of its own makefile.
There are two edits:

- `core/SolverTypes.h`: the default argument of `mkLit` moves from the friend declaration to the
  definition, because current compilers reject it there.
- `core/Solver.h` and `core/Solver.cc`: a `removed_clauses` counter, raised once for each removed
  clause.

`peer_include/zlib.h` declares the two zlib names that MiniSat's DIMACS reader mentions. The driver
does not use that reader, and nothing links zlib.

Both sides use MiniSat's default options and random seed. The port leaves out assumptions, released
variables and the asynchronous interrupt, which the peer still tests for.

The Hirsel side checks list bounds and integer overflow. The peer is built without assertions, so
it checks neither.

## Run

From an unpacked bundle:

```sh
bash hirsel-perf/run --rows sat
```
