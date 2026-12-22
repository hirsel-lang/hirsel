# Front-end cases

`cases/**/*.hirsel` are the front-end corpus: one program per file, module
`local/app@1/main`, with `// expect:` header lines read by `law_board --scope corpus`, which
checks, builds and runs every case with the pinned `hirsel`:

- `// expect: accept`: no refusal and no unbuilt construct.
- `// expect: refuse RULE at LINE:COL`: one line per refusal; the set must match exactly.
- `// expect: kind TYPE KIND`, `// expect: holds TYPE a,b`, `// expect: size TYPE N`: a
  published summary (OWN-2, OWN-3, MEM-24), hand-derived.
- `// expect: field-root TYPE FIELD enclosing` or a named region: the field's published root (MEM-6).
- `// expect: outlives FUNCTION A B`: the published reflexive/transitive region relation.
- `// expect: gap WHAT`: one line per kind of construct this implementation does not build
  yet, however many times the case reaches it.
- `// expect: run f(A,B) = R` or `= fail Cause`: a generated test calls `f` in a native build
  and compares its value or its cause. Values are written at the signature's types
  (`-3`, `true`, `0.5`), comma-separated without spaces. `= fail Kind@LINE:COL,...` also states
  each cause's site. A trailing `trace` or `used N` states counts that only the retired
  evaluator kept: the value or cause is still compared, and the line reports `accounting`.
- `// expect: on TARGET ...`: the line's verdict for that target. Another target's verdict never
  stands in for it.
- `// native: ...`: an expectation that only a native run can meet.
- `// fixture: source PACKAGE MODULE [test]`, `// fixture: stated_loops` and
  `// fixture: bound MODULE RECORD FIELD LEAST MODULE.CONSTANT`: a module or manifest field the
  case adds.

`cases.txt` is the ledger of every case. A row is `PATH COUNT` and, for each expectation the
compiler does not meet, a word saying how and the ordinals of the lines, starting at 1. Ordinal 0
is a fault of the case that no line covers. The `on-TRIPLE:N` field records the target of expectation N,
including native runs on Linux. `retired PATH COMMIT` names the commit that deleted a
case. The run fails on any difference from the ledger: a deleted case or line, a line
that produced no verdict, a new mismatch, or one the compiler now meets. A row may not
hold `lost`, the word for a missing verdict. After a compiler fix, copy the changed rows from
`cases.txt` in the run's log directory. A row that gets worse is a regression, not a refresh.

The same run checks every program in `docs/`, listed in the ledger under its document.
A passage that is not a whole program reports `names` or `statements`.

The corpus also checks `fixtures/ice-places-358-*.hirsel` with std. The store case
uses its package's manifest. Both malformed programs require diagnostics; the
plain program with its reserved local renamed to `enc` must check.

Every case is checked against the one core package, `core/core/`, as every program is.
Use `// library: std` for std fixtures or `// library: runner` to load the runner
and its dependencies from their package manifests. A refusal that a package's API owes
its dependents is not a corpus case: it is one of that package's refusal cases
([PROG-4](../../docs/spec/programs.md#refusal-cases)), run by `hirsel test`, and the
runner's live in `core/programs/runner/refusals/`.
