# Legal chess trees and CDCL search

Run `make check CPU=25` with Linux taskset, Bash, GNU Make, Git, GCC/G++, zlib headers and Hirsel. Set `HIRSEL` to the compiler path if needed. The first build checks out [MiniSat](https://github.com/niklasso/minisat/tree/37dc6c67e2af26379d88ce349eb9c4c6160e8543) into the ignored target directory. Use `make measure` for subsequent paired samples. The C and C++ peers build with `-O3 -march=x86-64-v3`. Hirsel builds in release mode for `x86-64-v3`.

The tables give medians of [three paired runs](samples.txt) on logical CPU 25 of a shared Intel Core i9-13900, Linux x86-64, GCC 15.2 and Hirsel compiler `2a3f174d6bf33b96a2ee733429ddafd13c84a020f83772cd1b199ce1eb3287e1`. Each pair runs Hirsel then its peer. Elapsed times use monotonic clocks. Host contention varied substantially, especially in the first round. Small differences are inconclusive.

[`workload.json`](workload.json) runs `hirsel json` and `chess json` for the trees, and `hirsel FILE json` and `mini FILE` for one formula. Each prints one JSON line, so a profile samples the program itself.

## Chess

Both implementations use bitboards, sliding rays, castling rights attached to rook squares, en passant targets and all four promotion choices. Both bulk-count safe leaves with popcount and use no transposition cache. A king move, a possible pin, a check evasion or an en passant capture requires a final attack test. Timers exclude board setup. Both outputs must match [the canonical counts](perft.txt) independently. Additional laws cover the rook endgame and promotion positions from the [perft results collection](https://www.chessprogramming.org/Perft_Results).

| Board | Depth | Nodes | Hirsel ms | Mnps | C ms | Mnps |
|---|---:|---:|---:|---:|---:|---:|
| Start | 5 | 4,865,609 | 65.015 | 74.84 | 44.810 | 108.58 |
| Start | 6 | 119,060,324 | 1767.731 | 67.35 | 1216.842 | 97.84 |
| Kiwipete | 4 | 4,085,603 | 57.257 | 71.36 | 40.784 | 100.18 |
| Kiwipete | 5 | 193,690,690 | 2478.437 | 78.15 | 1705.720 | 113.55 |

## DIMACS

[The generator](corpus.c) pins two 180-variable, 768-clause random 3-SAT instances near the phase transition (xorshift32 seeds 4127 and 19876), eight pigeons in seven holes and 16 queens. [SHA-256](expected.sha256) checks each generated DIMACS file. Both solvers load clauses before timing. The measured solve includes propagation and search. Hirsel uses linked two-watch lists with blocking literals, first-UIP learning, nonchronological backtracking, phase saving, VSIDS with 0.95 decay and Luby restarts in units of 100 conflicts. It scans variable scores and keeps learned clauses. MiniSat uses its core solver with default heuristics. The two search orders differ.

Each SAT result must provide a complete assignment in variable order. The independent C checker evaluates every original clause against each model. Both verdicts must match one another and [the pinned answers](verdicts.txt). UNSAT is cross-checked with MiniSat without a proof trace. The laws also exhaust all 256 subsets of the eight sign patterns on three variables.

| Input | Variables | Clauses | Verdict | Hirsel ms | MiniSat ms | Conflicts H / MiniSat |
|---|---:|---:|---|---:|---:|---:|
| random-a | 180 | 768 | UNSAT | 123.943 | 133.830 | 6990 / 14415 |
| random-b | 180 | 768 | SAT | 10.481 | 30.284 | 1269 / 4234 |
| pigeon | 56 | 204 | UNSAT | 193.411 | 56.915 | 6464 / 10483 |
| queens | 256 | 6336 | SAT | 1.062 | 0.822 | 152 / 108 |

## Profiling observations

* Filtering possible pins using rays through friendly pieces toward enemy sliders cut Hirsel's four-search instruction count from 101.33 billion to 48.34 billion. The same change was applied to C. In separate CPU 25 `perf stat -e instructions:u,branches:u,branch-misses:u` runs the final algorithms retired 48.34 / 33.14 billion instructions, 4.12 / 1.53 billion branches and 18.94 / 9.01 million branch misses (Hirsel / C).
* Hirsel emits hardware `popcnt`. GCC also selects BMI1 `blsi` and `blsr` for extracting and clearing the low bit. Those instructions were absent in the Hirsel executable. The Hirsel leaf-count path spills state around the count and retains an unsigned overflow branch on accumulation. The native CPU targets differ, so instruction selection alone cannot explain the timing gap.
* Cycle samples on pigeon cluster in watch traversal. At offsets around `0xf134` and `0xf1be`, disassembly shows dependent loads through the watch, clause offset, literal and value arrays, repeated length checks, a checked slot addition and stack reloads. These are candidates for better bounds elimination and register allocation. The linked representation and differing solver heuristics also affect locality and the number of visits. The timings do not separate these costs.
