# Bare Linux runtime objects

This compiler is a separate tool for trusted kernel, host and simulator sources.
It reads one Hirsel source unit from stdin (up to 4 MiB) and writes either
an x86-64 ELF relocatable object or an indexed SysV archive to stdout.
The archive contains that same object as `runtime.o`. There is no entry point,
task shell, allocator, stack probe, unwinder or implicit runtime import.

From the repository root, build and exercise the tool with the pinned seed.

```sh
cd compiler
H=$HOME/.cache/hirsel/self-host/hirsel
export HIRSEL_CACHE_DIR=$HOME/.cache/hirsel
"$H" build hirsel-runtime-build -o rt-build
./rt-build --runtime-build --emit=obj < hirsel-runtime-build/tests/fixture.hirsel > rt.o
./rt-build --runtime-build --emit=archive < hirsel-runtime-build/tests/fixture.hirsel > rt.a
bash hirsel-runtime-build/tests/consumer.sh ./rt-build "$H"
```

Use one invocation per translation unit. Concatenate source files with a
newline between them to put multiple units' functions in a single object.
The tool accepts only explicitly marked public definitions. The normal Hirsel
checker rejects private kernel bodies. No program grant selects this mode.
Only link output from trusted runtime builds. Raw addresses, call signatures,
synchronization, syscall choices, and stack capacity are the runtime author's
responsibility.

See the [compiled fixture](tests/fixture.hirsel) for complete functions.
The [consumer check](tests/consumer.sh) adds every sized operation, including
`rt.atomic_fetch_add64(p, x, Relaxed)`, and tests both linkage formats.

## Source and ABI

* Export each function as `@private_kernel pub fn hirsel_core_NAME(...) -> u64 noalloc`.
  Omit the result or write `-> ()` for void. Use ASCII C identifiers.
  Up to 64 plain `u64` arguments follow System V AMD64, including stack
  arguments. Pass addresses as words. Results use RAX. The frame holds up
  to 64 KiB of locals and temporaries. There is no automatic stack growth.
* Use direct calls for functions in the same unit. `c.name(args...)` imports a
  word-returning C function and `c_void.name(args...)` imports a void one.
  A symbol must have one consistent signature throughout the unit. Bindings
  cannot shadow each other or the reserved names `rt`, `c`, `c_void`.
  Pass structs by address. Floating-point, aggregate and indirect calls
  are outside this first ABI.
* The supported body subset includes word literals, `let`, `let mut`,
  assignment, blocks, tail results, `if`, `while`, unsigned comparisons,
  bitwise AND, OR and XOR, logical shifts (low six count bits), and
  wrapping word addition, subtraction and multiplication. Arguments evaluate
  left to right. Unsupported syntax or signatures refuse the entire output.
* `rt.syscall(number, args...)` takes zero through six Linux syscall
  arguments and returns the raw word, including negative errno in two's
  complement. It uses RAX for the number and RDI, RSI, RDX, R10, R8, R9
  for the arguments.

## Memory

Replace `W` with `8`, `16`, `32` or `64`. Reads zero-extend to a word.
Writes and comparisons use the low W bits. Supply valid live addresses,
natural alignment for atomics, and nonoverlapping ranges for copy.

| Call | Result |
| --- | --- |
| `rt.loadW(p)`, `rt.storeW(p, x)` | Word, void |
| `rt.copy(dst, src, byte_count)`, `rt.zero(dst, byte_count)` | Void |
| `rt.atomic_loadW(p, order)` | Word |
| `rt.atomic_storeW(p, x, order)` | Void |
| `rt.atomic_casW(p, expected, desired, order)` | Observed old word on success or failure, strong CAS |
| `rt.atomic_exchangeW(p, x, order)` | Old word |
| `rt.atomic_fetch_OPW(p, x, order)` | Old word for `add`, `sub`, `and`, `or`, `xor` |
| `rt.fence(order)` | Void |

Orders are literal names. Loads accept `Relaxed`, `Acquire`, `SeqCst`.
Stores accept `Relaxed`, `Release`, `SeqCst`. Read-modify-write accepts
all four plus `AcqRel`. Fences accept all except `Relaxed`. The emitter
preserves instruction order. On x86 TSO, aligned loads and non-SC stores
use MOV, SC stores use XCHG, SC fences use MFENCE, and the weaker fences
need no instruction. Locked operations give full ordering including on
CAS failure.
