# Translation corpus

`corpus/` holds small functions that together use everything
`tools/self-hosting/prove_translate*.hirsel` translates and every core function modelled in
`tools/lean/Hirsel/Model`. Each function runs twice on the same generated inputs: compiled by
Hirsel, and as the Lean the translator wrote for it. The two must return the same value or fail
for the same reason. The compiled program is the reference.

The functions of `corpus/memory.hirsel` run in a second program, whose memory is so small that many
of their requests are refused. Each returns what memory answered, in order, in front of its result.
Lean is given those answers and must then return the same result, so the comparison covers what the
program does after a refusal, and which requests it makes.

Functions in `corpus/refused.hirsel` must be refused. A new construct needs a function here; the
runner finds the functions and their input types itself.

## The runner

The translator reads the checker's own tables, so `runner.hirsel` builds only in a package that has
the compiler's sources. Copy `compiler/hirsel-compiler`, add the `prove_translate*.hirsel` files as
module `prove_translate`, `wire.hirsel` as `wire` and `runner.hirsel` as `main`, and grant `Args`,
`Stdout`, `Stderr`, `ReadOnlyDir("root")`, `ReadOnlyDir("store")`, `ReadOnlyDir("checkout")` and
`Dir("out")`. When building, bind `root` to the workspace to read, `store` to the package store,
`checkout` to this repository and `out_dir` to an empty directory, called OUT below.

- `runner corpus` writes to OUT: the inputs in `data/cases.txt` and `tight_data/cases.txt`, the
  Hirsel programs `real/` and `tight/`, which differ only in their memory limit, and one Lean file
  for each module in `lean/`. It translates each function twice and fails if the two texts differ.
- `runner compare REAL LEAN…` compares what the two sides printed and lists every difference.
- `runner probe MEMBER [N [FILE…]]` reads every function of a workspace member and prints what is refused,
  by construct. File names restrict the probe to those sources and print each refusal with its location. With `N` it also writes the Lean it could produce, `N` functions to a file.

## A run

1. `runner corpus`
2. In `tools/lean`: `lake build Hirsel.Model`. Let it finish before the next step.
3. In `OUT/real`, `hirsel lock . --offline`, then
   `hirsel test . --exact local/prove_corpus@0/main/cases --rebind-dir root=OUT/data --rebind-dir out=OUT/data`,
   which writes `OUT/data/real.txt`. It is a test because only a test may call a rule.
4. For each file, in `tools/lean`:
   `lake env lean --run OUT/lean/Corpus_seq.lean OUT/data/cases.txt > OUT/data/lean_seq.txt`
5. `runner compare data/real.txt data/lean_seq.txt …`, with every Lean result listed.
6. The same for the program with little memory, in `OUT/tight` with both directories bound to
   `OUT/tight_data`. Lean also reads the real results here:
   `lake env lean --run OUT/lean/Corpus_memory.lean OUT/tight_data/cases.txt OUT/tight_data/real.txt > OUT/tight_data/lean.txt`,
   then `runner compare tight_data/real.txt tight_data/lean.txt`. This fails if memory was never
   refused.
