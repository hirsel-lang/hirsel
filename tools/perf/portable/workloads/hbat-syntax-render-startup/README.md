# hbat startup and syntax rendering

The [portable workload](workload.json) compares [htools](hirsel/NOTICE.md)
at `14064d78132d327f61bf002ec36dae50c2792147` with
[bat 0.27.0](https://github.com/sharkdp/bat/tree/a1a7917e6bdceb8ba0563254b339935df914c9db).
Both release builds target x86-64-v3. The [Makefile](Makefile) checks
the peer archive before extraction. It selects the Linux target explicitly
so that fat LTO and one codegen unit apply to target crates, leaving Cargo
build scripts and procedural macros on the host.

From this directory, choose an idle logical P-core and run the following
commands. The optional measurement target uses Linux perf, taskset and jq.
It keeps the raw counter files and JSON replies in the setup directory.

```bash
setup=$(mktemp -d)
make -C "$setup" -f "$PWD/Makefile" check
make -C "$setup" -f "$PWD/Makefile" measure CPU=10
```

## Corpus and oracle

[SplitMix64](corpus.rs) starts at `0x48424154`. Each of the 64 small
files has 120 lines and 4,096 bytes. The warm bundle totals 12,582,912
bytes and 240,000 lines in seven documents. Both sets cycle through Rust,
C, JSON, TOML, SQL, Python and shell. The generator varies UTF-8 names,
literals, escapes, nested Rust comments and line comments. Padding is part
of the input. [corpus.sha256](corpus.sha256) covers all 79 files on disk.
The other eight paths must be absent.

[The oracle](oracle.rs) checks all 71 source files. It builds the numbered
answer directly from each input, then compares both plain outputs byte for
byte, including leading and trailing spaces and every newline. Upstream
hbat emits unpadded numbers followed by two spaces and returns 2 on read
failure. The workload CLI uses bat's four-column minimum and one separator
and returns 1 for whole-file read failure. The driver passes hbat an explicit
language. Bat uses `--style=numbers --decorations=always --paging=never`
so the gutter survives a pipe, with wrapping off and no Git changes field.

With `--color=always`, the oracle parses every SGR sequence, rejects
overlapping styles, unpaired resets, other escapes and color across a line
break, and requires exact recovery of the numbered bytes. It counts runs
of identifier and number bytes, backslash escapes, comment delimiters and
individual punctuation tokens outside the gutter. It requires the complete
first word on every source line to be colored. The counts agree on 106,449
tokens in the small files and 3,617,136 in the warm bundle. Structural
tokens describe visible source. The engines choose different style spans.
The pinned Hirsel renderer colors a short keyword list and `//` comments.
Bat runs its syntax grammars with the TwoDark theme. Each output must
also match its own frozen SHA-256 in [answers.txt](answers.txt).

Eight missing paths require exit 1 and empty stdout. Four invalid UTF-8
files require exact numbered replacement text from both engines. Four more
contain NUL as well. Hirsel preserves NUL and replaces the invalid byte.
Bat suppresses the binary data and emits a warning naming the file. Both
fallbacks require exit 0, valid UTF-8, balanced styling and a pinned digest.

## Timed boundaries

- `startup` warms all inputs, then alternates 501 fresh hbat and 501
  fresh bat processes, cycling the 64 paths in order. Each clock spans
  direct spawn, pipe drain and exit. The admission run uses two separately
  controlled perf sessions so each launch contributes to its own arm.
  A single-engine portable sample uses the same alternation and enables
  counters only for the selected arm.
- `render` preloads the seven documents, then measures
  `highlight.language_for` and `highlight.render` against
  `PrettyPrinter::print_with_writer` into memory. Both programs hold the
  full ANSI result until the counters stop.
- `print` uses the same documents and calls `PrettyPrinter::print`
  directly. Both engines now include writing and draining stdout. The
  oracle requires this output and the in-memory rendering to agree byte
  for byte within each engine.

The [driver](driver.rs) excludes warm startup, input reads, peer asset
initialization and all hashing from the warm intervals. A start byte
and a completion marker delimit each batch. The output sizes differ
substantially. Hirsel emits 15,668,625 bytes with 342,857 resets. Bat
emits 75,085,527 bytes with 4,182,848 resets. Times include that difference
in grammar and formatting work. They cannot isolate compiler performance.

## Measurements

Hirsel `243a7f4e4a1d802670a5996f8b933bb875595ead` and rustc 1.99.0 ran
on an Intel Core i9-13900, logical P-core 1. [Raw measurements](measurements.tsv)
include one warm-up pair per row (pair 0), followed by Hirsel, bat, Hirsel,
bat. Each startup pair alternates at launch granularity. The table gives
the arithmetic means of pairs 1 and 2. Times are elapsed nanoseconds.
Instructions and cycles count user mode only. Both `cpu_core` events ran
100% of each window and both `cpu_atom` events read `<not counted>` in
all 18 samples. Every output digest matched.

| Row | Unit | Hirsel ns | bat ns | Hirsel instructions | bat instructions | Hirsel cycles | bat cycles |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| startup | launch | 817,496.7804 | 9,384,019.9721 | 728,616.8094 | 98,727,395.0968 | 710,289.7665 | 32,775,747.9132 |
| render | input byte | 3.6776 | 594.2123 | 58.4964 | 8,920.2063 | 14.5334 | 2,612.2471 |
| print | input byte | 5.2487 | 938.9473 | 59.8464 | 8,980.3025 | 20.9310 | 4,050.4502 |

An [earlier run](initial.tsv) on logical P-core 3 had more variable
Hirsel render times (85.80 and 58.16 ms) and cycle counts (286.45 and
183.82 million). We repeated the complete run on a second machine of
the same model with the same five executable hashes. The table uses
only that second run. Host load rose during that run. In particular,
the stdout row varied from 55.74 to 76.35 ms for Hirsel and from 10.32
to 13.31 s for bat. Treat those two pairs as individual observations
when comparing output costs.

## Sampled compiler issue

The release image of `bench` and the build with `--prof-markers`,
`--report-frames` and `--emit-evidence` had SHA-256
`b9184b455ebddb99d8c7e7892f141be2de20dd52f510ece410916f3c8ae00e67`.
The frame report put `highlight.render` at file offset `0x1f8640`
with 7,041 code bytes and a 480-byte frame. A single `hirsel prof exec`
capture had only 12 attributable samples. Across 32 runs of `bench render`,
`perf record -e cpu_core/cycles/u -c 400003` captured 2,103 samples
with zero lost. The kernel throttled sampling, so these counts only locate
hot code. Of 1,171 samples in the render frame, 394 fell in the word scan
at `0x1f87c0..0x1f87ee`. Keyword lookup had 162 samples, SGR emission 107
and `paint` 91. Compiler remarks reported `reuse_impure_call` and
`registers_full_across_call` on the style paths at lines 86–87 and 95–96.

The [outer loop](hirsel/packages/highlight/highlight.hirsel#L81) reads
an immutable byte view. It saves the length in `%rbx` at `0x1f873c`.
Immediately after checking the cursor against that length it reloads the
length and checks the same cursor again before reading a byte.

```asm
1f8944  cmp    %rbx,%r12
1f8947  jae    1f8ffc
1f894d  mov    -0x30(%rbp),%r10
1f8951  mov    0x8(%r10),%r8
1f8955  cmp    %r8,%r12
1f8958  jae    1f9ba9
1f895e  mov    (%r10),%r9
1f8961  lea    (%r9,%r12,1),%rax
1f8965  mov    %rax,-0x28(%rbp)
1f8969  movzbq (%r9,%r12,1),%rsi
```

The [delimiter-search-length-recheck reduction](../../../mine/veins/delimiter-search-length-recheck/)
retains a read-only `list.find_byte` on the slash path and a running
order-sensitive hash. The two guards at `0x7254` and `0x725e` precede
the byte load at `0x726b`. A separate `perf record` at period 200,003
caught one sample at the intervening length reload and two at the second
compare. Replacing only the search with
`while at < len && data[at] != 10 { at += 1 }` makes the first test
branch straight to the load at `0x743a`. The [probe](../../../mine/defect_probes.hirsel)
requires the same cursor, header, byte fold and slash test in sampled code.
The [law](../../../mine/tests/vein_liveness_laws.hirsel) checks both traces
and rejects mismatched registers and an incorrect direct target.

The C twin includes an explicit abort for a failed second bounds check.
With `-O3 -march=x86-64-v3 -ffp-contract=off`, GCC 15.2.0 and Clang 21.1.8
each retain one input guard, a byte load, XOR, multiply by 31, slash test
and conditional `memchr`. GCC uses the bound at `0x111c`, load at `0x10f4`
and call at `0x1148`. Clang uses `0x11bb`, `0x11c1` and `0x11ed`.
Swapping the first two bytes of the input changed the C result at 100,003
iterations from `6324382070672040832` to `18126237021008441110`.

[Seven rounds](reduction.tsv) at each of 100,003, 10,100,003 and
20,100,003 iterations ran on logical P-core 3, reversing the engine
order within each pair every round. All 84 results matched the expected
hash at their size. Both `cpu_core` events ran 100% of each interval and
both `cpu_atom` events read `<not counted>`. Differences between the first
and last medians give the following costs per iteration.

| Build | Instructions | Cycles |
| --- | ---: | ---: |
| Hirsel with `list.find_byte` | 20.2553 | 3.7497 |
| GCC | 16.4043 | 3.1085 |
| Clang | 14.4255 | 4.3583 |
| Hirsel with inline search | 16.7872 | 3.2399 |

The [baseline](../../../mine/veins/delimiter-search-length-recheck/baseline.hdata)
records 1.234761 times GCC's instructions and 1.206306 times its cycles.
Clang retired fewer instructions but took more cycles than Hirsel.
These ratios describe the whole reduction. The search implementation
also changes between the two Hirsel builds.
