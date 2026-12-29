# XLS OLE2 / BIFF8 read

This workload compares Hirsel's pure-Hirsel Excel 97-2003 (MS-XLS) reader with
`libxls/libxls` 1.6.4. The three timed rows assemble preloaded OLE2 `Workbook`
streams (`ole2`), open workbook metadata and SST shared-string tables (`open`),
and decode all worksheet BIFF8 cell grids (`cells`). Disk I/O, corpus
generation, process startup, oracle hashing, and result disposal are outside
each perf window.

## Reproduction

The pinned package archives are in [package](package), and `hirsel.lock` pins
the workbook and XLS package roots. The archives were packed from
`hirsel-lang/documents` commit `e569dcabf7ea7c8061add3d8549ae99feb60d82b`,
`packages/xls/{xls,ole2,biff,cells,strings,utf16,layout}.hirsel` and
`packages/workbook/`. The C peer is built directly from the codeload archive of
`libxls/libxls` commit `34c7cc6da1c005c1385992c73529546b66838c78` (`v1.6.4`).

```bash
w=$PWD/tools/perf/portable/workloads/xls-ole2-biff8-read
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
"$HIRSEL" build "$w/hirsel" --release --frozen --target-cpu x86-64-v3 \
  --grant Args --grant Clock --grant Stdout --dir "$out" -o "$out/hirsel"
make -C "$out" -f "$w/Makefile" check
```

`Makefile` verifies every source and package SHA-256 before compiling. It uses
`clang -std=c11 -O3 -DNDEBUG -march=x86-64-v3 -flto` for the peer. The package
tests are discovered by Linux CI through `ci-check portable-laws`.

## Corpus and oracle

`corpus.c` freezes 12 deterministic valid BIFF8 OLE2 `.xls` workbooks
(25,917,952 bytes total) from SplitMix64 seed `0x42494646`:

- `book-0..2.xls`: dense numeric grids up to 65,536 x 32 packed with `MULRK`,
  `RK`, `NUMBER`, and `BOOLERR` cells over fragmented FAT/DIFAT sector chains.
- `book-3..5.xls`: shared-string catalogs with multi-`CONTINUE` SST tables
  mixing compressed 8-bit Latin-1 and UTF-16LE strings across `LABELSST` and
  inline `LABEL` cells.
- `book-6..8.xls`: multi-sheet financial ledgers combining RK edge encodings,
  floating-point `NUMBER`, booleans, error codes, and blank spans.
- `book-9..11.xls`: small streams stored inside the OLE2 MiniFAT container.

Sixty-four negative files (`bad-0..63.xls`) cover bad OLE2 signatures, cyclic
FAT chains, missing `Workbook` streams, truncated BIFF records, out-of-range
SST indexes, and BIFF5 / encrypted workbook rejections.

`peer.c` and `hirsel/main.hirsel` serialize canonical sheet catalogs,
dimensions, UTF-8 decoded string cells, boolean/error tags, and bit-for-bit
IEEE-754 f64 bit patterns on `RK`, `MULRK`, and `NUMBER` cells, plus 6-class
refusal codes across all 64 negative files. All 12 valid grids (`2,595,600`
populated cells) and all 64 negative classifications matched byte for byte.
`answers.txt` pins all 89 SHA-256 digests.

## Measurements

The scored rows use six interleaved pairs, with pair 0 as warmup and pairs 1
through 5 scored. Measurements ran on `bazelbox-04`, Linux `7.0.0-48-generic`,
13th Gen Intel Core i9-13900, P-core 2, with the governor changed from
`powersave` to `performance` and restored by an exit trap. The shared kit was
`243a7f4e4a1d802670a5996f8b933bb875595ead` (driver
`ed603e6b79223a0c52a78af83ddcabb9573a21562435078a54b0c678d5f3dc17`); clang was
Ubuntu clang `21.1.8 (6ubuntu1)`. All four events reported `100.00%` on
`cpu_core`, with `cpu_atom` `<not counted>`.

| Row | Units | Hirsel cycles | libxls cycles | Ratio | Hirsel instructions | libxls instructions | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ole2` | 96 | 99,510,925 | 216,464,987 | 0.460 | 104,361,953 | 131,327,881 | 0.795 |
| `open` | 96 | 181,924,000 | 371,212,678 | 0.490 | 387,783,462 | 1,132,214,689 | 0.342 |
| `cells` | 2,595,600 | 2,958,568,586 | 2,531,245,168 | 1.169 | 9,717,081,054 | 7,882,002,974 | 1.233 |

The release binary and the `--prof-markers --emit-evidence --json` twin have
the identical SHA-256
`3a08be3f65b7ddcf516bbfc585197d69d20f65beac3a2127b0679c24aef4617e`.
The pinned peer binary SHA-256 is
`88e196f9b3ef2783966b31803a9c84d9fb1727671f7ee29f869a3c86c7771dc0`.

## Mining

Release perf profiles and full DWARF-symbolized disassembly of `cells` (where
Hirsel is 1.169x cycles / 1.233x instructions vs `libxls`) isolated two new
compiler codegen veins and reproduced four existing open veins:

- **New:** `x64-narrow-store-wide-reload` (1.651x insns, 1.578x cycles; >5% of
  `cells` cycles across `workbook/decimal:98`, `xls/content_of:379`, and
  `core/string/integer_field`): 8-byte scalar writes to a stack temporary
  followed immediately by 16-byte `movups`/`movdqu` loads into the return slot
  trigger x86-64 store-to-load forwarding stalls.
- **New:** `x64-mod-div-recomputes-quotient` (1.391x insns, 1.464x cycles;
  `xls/shortest:72`): branching on `x % 10 == 0` and then computing `x / 10`
  emits two full magic-multiply `mulx` + `shr $0x3` divisions instead of reusing
  the quotient or using a modular-inverse divisibility test.
- **Reproduced existing open veins:** `x64-list-clone-shuffles` (`xls/place:330`,
  8.05% of `cells`), `x64-float-self-compare` (`xls/shortest:57`),
  `x64-float-div-finite-nan` (`xls/decoded:48`), and
  `allocator-prefetches-null-link` (`list_reserve` / `list_one_block`).

All six veins have registered probes in `tools/perf/mine/defect_probes.hirsel`
and passed 3-size x 7-matched-pair evaluation in `reductions.tsv`.
