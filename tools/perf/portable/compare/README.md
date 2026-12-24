# Checked compiler comparisons

Run the portable comparison on one Linux x86-64 hybrid host with `perf` access to
the core PMU and precise user instructions. The runner needs GNU binutils,
taskset, rustc, clang and gcc on PATH. It invokes each tool directly. Choose a P-core
in `/sys/devices/cpu_core/cpus`. The two executable paths may name different kits.
The first builds the runner. Only the second builds the timed Hirsel programs.

## Stage

From a Hirsel checkout with the public benchmarks checkout beside it, stage only
the packages the comparison uses. Its workspace excludes unrelated network
packages and their toolchain-specific bindings. Keep the same stage for later
runs. Never replace the enclosing checkout's workspace file.

```sh
stage=$HOME/.cache/hirsel-scratch/comp-opt-bench
mkdir -p "$stage/inputs"
git -C ../hirsel-public-benchmarks archive 7d2380ceb8ef22a737a5ae500be3e0d14d0e4382 radix-retriever/bench |
  tar -x --strip-components=1 -C "$stage/inputs"
git show 578f3bbbd732b943c4b19f10926d8c7a158909f0:compiler/hirsel-workspace-analysis/merge.hirsel > "$stage/inputs/merge.hirsel"
url=https://raw.githubusercontent.com/kujolang/kujo/976109f8af9473fe140744d2eeb277f3be167587/benchmarks/radix-cat
curl -fsSL "$url/retriever/dog.gray" -o "$stage/inputs/dog.gray"
curl -fsSL "$url/radix.rs" -o "$stage/inputs/radix.rs"
rsync -aR tools/perf/{model,host,runners,ledger,board,portable/compare,portable/workloads/vector/reduce} "$stage/"
cd "$stage"
cp tools/perf/portable/compare/workspace.hdata tools/perf/hirsel.hdata
```

The runner pins both Kujo downloads and the consumer inputs by SHA-256.
Keep the image out of source control. To stage on another host, transfer the
same tree there before building. Keep `comparisons/` with the stage or restore
it in full to retain the ledger.

## Run

```sh
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel" HIRSEL_MAX_JOBS=8
export PATH="$HOME/.cargo/bin:$PATH"
"$HIRSEL_CACHE_DIR/self-host/hirsel" build --release tools/perf/portable/compare --grant Exec=host -o compare
./compare "$HOME/.cache/hirsel-scratch/cutover-kit/kit-plain-3e15064dab/hirsel" 2
```

The runner prints the new directory immediately and the board and sealed segment
after committing. A failure retains the partial raw files without advancing the
ledger. Each process has an argv JSON array, stdout and stderr. Reuse the same
working directory for those commands. The generated peer source files are the
compiler inputs. The Hirsel executable has no embedded remark instrumentation.
The runner checks its build ID against the detached remarks before reading them.

## Read the result

- `PERF.md` links to the hot function, binary and function sizes, static remarks,
  samples, compiler versions and conditions. The ledger in `comparisons/` records
  the newest segment per compatible host, CPU, governor, controls and method.
  Each segment links to its predecessor and records the output, counter and
  command digests for every checked round. Changing the Hirsel kit alone keeps
  the comparison series. `NA` means no comparable predecessor.
- `board.tsv` reports measured medians and signed changes per million elements.
  The raw median, min, nearest-rank p95 and max columns retain the original units.
  Process counters include setup, I/O, checks, warmup and teardown. Wall and task
  time come from perf duration and task-clock. Multiplexed counts are refused.
  Separate precise instruction recordings locate executed functions. Their
  histograms do not enter the counters or times.
- `misses.tsv` orders supported code patterns by the whole-process instruction
  gap to checked Rust. A consumer contributes once, regardless of peer count,
  sample count or repeats. Distinct kernels count separately. The recognizers
  are conservative and specific to the observed x86 disassembly. A changed
  register allocation or inlining can require new evidence. No gap is a prediction
  of how much a compiler change will save.

## Inputs and semantics

All four engines run once in every slot of a four-round rotation. All peers target
baseline x86-64. The direct compiler uses its default x86-64 Linux release target.
Rust checks overflow, except explicit wrapping operations. C checks data-dependent
scatter indices and uses unsigned arithmetic. It has no general bounds or overflow
traps. Input bounds keep all non-wrapping values representable. Report these C
comparisons separately from the checked Rust reference.

- **Radix** restores one million u64 pixels with two stable scatters. The Kujo
  control keeps the pinned kernel in a named function and gains a stability check.
  Each engine checks pass-one stability outside timing and full restoration every
  iteration. The process includes 109 shuffles and restores. The kernel median
  covers 432 restores after excluding each process's first restore. Hirsel also
  verifies the input digest in process. Buffer growth, stack histograms and I/O
  differ across languages.
- **Sum and count** use the existing portable vector workload, 200 passes over
  1,000,003 u32 values. Each engine must return 776467732 and 19900 respectively.
  The logical width and wrapping rules match. The physical stride may differ.
- **Lines** runs the compiler workspace merge line-index builder on its pinned
  source. Every process scans 42,219 bytes 1,000 times and sums every resulting
  offset outside the clock. The required checksum is 28695587000. This measures
  byte search and growing collections in a compiler function. It makes no claim
  about compiling an entire program.
