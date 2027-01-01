# Regular expression engines

Run `bash hirsel-perf/run --rows regex` in the Linux x86-64 bundle. Select one
comparison with e.g. `--rows regex/pike-nested`. Setup uses GNU Make, GCC,
GNU ar and rustc (edition 2021). No network or package manager is needed.

## Inputs and selection

`corpus.c` generates original UTF-8 texts and patterns under the repository
licence using POSIX lrand48 seeded with 0x24ad683. All searches start at byte
zero and continue at the end of the last match on the same text. No pattern
matches the empty string. All alternatives have leftmost-first semantics.

| Row | What it exercises |
| --- | --- |
| dfa-branches | Twelve alternatives with disjoint starts and no shared literal |
| dfa-bounded | Three bounded repetitions with many possible starting positions |
| dfa-churn | `[ab]*a[ab]{14}` on bursts of random bits among long runs, forcing repeated cache clears |
| dfa-reverse | Long runs of lowercase letters and digits followed by a bounded uppercase run |
| pike-nested | Overlapping repetitions, nested groups and a nonparticipating capture |
| pike-optional | Sixteen captured optional a's followed by sixteen mandatory a's on sixteen bytes |
| pike-unicode | Overlapping Greek and Letter classes spanning multiple UTF-8 bytes |
| meta-boundary | Unicode word boundaries around bounded ASCII runs |
| meta-classes | Three adjacent classes with variable widths |
| meta-literal | A plain literal among random letters and digits |
| meta-short | Repeated literal searches on one 50-byte log entry |
| meta-prefix | A literal followed by bounded digits, including near misses |
| meta-tiny | A rejected prefix and a hit on one 27-byte subject |
| meta-ten | Ten color names of varying lengths |
| meta-many | Two hundred color and item pairs, including rejected suffixes |
| meta-folded | Case-insensitive literal with three casings |
| meta-absent | A rare literal absent from four MiB of text |
| log-common | The word `the` in log lines, where it is frequent |
| log-suffix | File names in log lines, found by their `.json` ending |
| log-inner | Addresses in log lines, found by their fixed domain |
| log-line | A level at the start and a word later in the same line |
| log-levels | Three level names before one word |
| log-word | A plain word between word boundaries |
| log-field | A quoted key and value with optional space between them |
| pcre-reference | Captured words followed by a back-reference, with both hits and misses |
| pcre-partitions | A failing nested repetition enumerates partitions before the other branch succeeds |
| compile-branches | Compile the twelve alternatives repeatedly and search with the final program |

The portable runner uses [regex 2.9.1](https://github.com/hirsel-lang/regex/tree/3b68d734fc55797cc0cf50a3508a51c3ec5c11d4).
Its [workspace](package/workspace.hdata) pins the library and its Unicode
dependency in `package/regex.hpkg`. The [aggregate workspace](../../../hirsel.hdata)
keeps the regex root shared by AWK and the query evaluator.

The original diagnostic build counted entries to `dfa_search` in both
directions, cache clears, retries and entries to `pike_run`. The measured builds contain no
probes. The four DFA, three Pike, boundary and classes patterns had
`NoPrefilter`. Both PCRE patterns had no
lead literal, final literal, literal-only path or follow sieve.

- DFA uses `find` with a 256 KiB budget shared by the two tables and scratch.
  The original diagnostic build used both directions on every hit. On
  `dfa-reverse`, regex 2.9.1 finds the boundary between the two disjoint
  ASCII classes directly. On `dfa-branches`, it advances all twelve
  alternatives with a Shift-And mask for each byte. Rust's hybrid regex still uses a forward and a
  reverse search with 128 KiB per direction and no prefilter. The churn
  input cleared both implementations' forward caches repeatedly.
- Pike uses `captures` with the default cache. Hirsel locates the match and then
  retraces it for the groups. On `pike-optional`, a branch that needs more
  bytes than remain in the match is skipped. None of these inputs enters
  Hirsel's Pike VM. The `pikevm` column runs Rust's PikeVM directly with no
  prefilter. The `meta` column records the same groups with Rust's own choice of engine and
  prefilters, which is the closer comparison.
- Public search uses `find` with the default cache and Rust's meta engine
  with its ordinary strategy selection and prefilters enabled. Hirsel tests
  `meta-boundary` at both ends of each eligible run. On `log-common`, a false
  hit on the outer bytes can switch the search to comparing all three at once.
  The compile row uses these same APIs. The log rows also run PCRE2, with its start
  optimization enabled, as interpreter and JIT.
- The separate backtracking API uses PCRE syntax with the default step and
  scratch limits. PCRE2 uses UTF mode on validated text, with start
  optimization disabled in these two rows. Both versions use pcre2_match. Only the context
  column invokes pcre2_jit_compile. The interpreter is the comparison target.
  Limits, allocation strategies and step accounting differ. Any limit error
  fails the run. Hirsel and safe Rust check indices, C and optimized Rust
  internals can use unchecked accesses.

## Oracle and measurement

Setup checks all rows before sampling. The drivers append start and exclusive
end offsets for every match in order, and all capture pairs including group
zero on both capture engines. Missing groups use two all-ones words. They
fold every 64-bit slot into the digest by XOR then wrapping multiplication
by 1099511628211, starting from 14695981039346656037. Every sample checks the
digest, match count, slot count and units against the peer and fixed values.

One thread. The perf FIFO and monotonic clock bracket the search passes,
including writing spans to preallocated storage. Search reuses the compiled
program and scratch across passes. Input, compilation, cache allocation,
hashing and output are outside. The compile row instead measures compilation
and dropping previous programs, then checks the final program outside the
window. One unit is one input byte per pass or one compilation.

## Vendored sources

The Makefile builds only the Linux x86-64 sources needed by the drivers.
Rust uses `-C opt-level=3 -C target-cpu=native` with the default engine,
Unicode and literal acceleration features. PCRE2 uses GCC with
`-O3 -march=native -DNDEBUG`, 8-bit units, Unicode and JIT.

| Source | Revision | Licence |
| --- | --- | --- |
| regex-automata 0.4.19 and regex-syntax 0.8.12 | [4226f21](https://github.com/rust-lang/regex/tree/4226f214c56e584304520adb9080bcc4c792390e) | [MIT](third_party/regex-automata/LICENSE-MIT), [MIT](third_party/regex-syntax/LICENSE-MIT) |
| aho-corasick 1.1.5 | [5178060](https://github.com/BurntSushi/aho-corasick/tree/5178060ce73d91938f8582d0360e3be031380440) | [MIT](third_party/aho-corasick/LICENSE-MIT) |
| memchr 2.8.4 | [9a17961](https://github.com/BurntSushi/memchr/tree/9a179612d1a534ccd33546b9b21b44cc4ab3dfa6) | [MIT](third_party/memchr/LICENSE-MIT) |
| PCRE2 10.50 | [0553d50](https://github.com/PCRE2Project/pcre2/tree/0553d50c83f3862d5100518110f83ff7f7fe3e49) | [BSD with PCRE2 exception](third_party/pcre2/LICENCE.md) |
| SLJIT | [23d64b7](https://github.com/zherczeg/sljit/tree/23d64b71b8f5fa51d774a01459770f7e1b68d371) | [BSD](third_party/pcre2/deps/sljit/LICENSE) |
