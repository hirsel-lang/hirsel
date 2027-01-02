| `rt.guarded_copy(dst, src, byte_count, resume)` | 1, or 0 if a fault handler continued at the address that the word at `resume` holds during the copy. The word is zero afterwards. |
# Bare runtime objects

`hirsel-runtime-build` compiles trusted runtime sources into an x86-64 ELF
object or SysV archive by default (`--target=linux-x86_64`). Select
`--target=linux-arm64` for AArch64 ELF. Android shared libraries use
`--target=android-x86_64` or `--target=android-arm64`. For arm64 Mach-O objects and BSD
archives, select `--target=darwin-arm64` for macOS, `--target=ios-arm64` for
iOS devices or `--target=ios-sim-arm64` for iOS Simulator. All three target
version 26.0. Each archive contains one deterministic `runtime.o`.
The compiler and machine-code emitter are Hirsel. Only the ABI tests use a C
compiler. There is no implicit allocator, entry point, task shell or unwinder.

```sh
H=$HOME/.cache/hirsel/live/hirsel
export HIRSEL_CACHE_DIR=$HOME/.cache/hirsel
"$H" build compiler/hirsel-runtime-build -o rt-build
"$H" test compiler/hirsel-runtime-build -j 2 --test-timeout 300
make -sf runtime/tests/Makefile HIRSEL="$H"
target/runtime-tools/host target/runtime-tools/driver runtime-build-consumer ./rt-build "$H"
./rt-build --runtime-build --emit=obj < compiler/hirsel-runtime-build/tests/fixture.hirsel > rt.o
./rt-build --runtime-build --emit=archive compiler/hirsel-runtime-build/tests/package > libhirsel_rt.a
```

Pass any number of files and package directories beneath the working directory.
For a package with `bare/` or `native/`, the tool selects the direct
`.hirsel` files in those subdirectories. Otherwise it selects the direct
`.hirsel` files in the given directory. Directory contents are sorted by
path. With no paths the tool reads one unit from stdin. The combined input
limit is 4 MiB. `--rename=OLD:NEW` renames one public definition or import, and
`--hidden=NAME` keeps a definition out of the exports of a linked image. Arguments retain their own source boundaries and share one
declaration namespace. Syntax, signature and lowering errors refuse the
whole output before any bytes are written.

`--runtime-archive --target=darwin-arm64 [--abi=FILE] OBJECT...` writes a BSD
archive of the named arm64 Mach-O objects. `--abi` adds a member that holds the
file as the archive's foreign ABI text. `--runtime-inspect --target=darwin-arm64 FILE`
reports one Mach-O file, or every member of a BSD archive, as text lines:

| Line | Meaning |
| --- | --- |
| `object CPU KIND NAME` | Start of a file, with its Mach-O header numbers |
| `command KIND` | Load command |
| `library KIND PATH` | Library or loader named by that command |
| `entry OFFSET` | Main entry offset |
| `import NAME`, `define NAME`, `private NAME`, `local NAME` | Symbol, without debug entries |
| `section SEGMENT,SECTION SIZE` | Section, with `--detail` |
| `reloc SEGMENT,SECTION TYPE NAME` | Relocation that names a symbol, with `--detail` |
| `in SEGMENT,SECTION ADDRESS NAME` | Section and address of a symbol, with `--detail` |
| `platform NUMBER FLOOR` | Build platform and deployment floor, with `--detail` |
| `index MEMBER NAME` | Archive symbol index entry, with `--detail` |

`--section=SEGMENT,SECTION` writes the bytes of that section instead.

Both read paths beneath the working directory and refuse damaged input
without writing to standard output.

The ordinary checker rejects private kernel bodies. No program grant selects
this lowering. Runtime authors are responsible for raw address validity,
exclusivity, pinning and release, stack capacity, callback and import
prototypes, orderings and syscall choices. Never link untrusted runtime code.

## Android embedded runtime

After building the tools above, run these commands from the repository root.

```bash
for target in android-x86_64 android-arm64; do
    target/runtime-tools/host target/runtime-tools/driver inputs runtime "$target" embed >"$target.list"
    (cd runtime && ../rt-build --runtime-build --target="$target" --emit=archive $(<"../$target.list")) >"$target.a"
done
```

Link the matching archive after the guest objects with NDK Clang using
`-shared -Wl,-z,defs,-z,max-page-size=16384,--exclude-libs,ALL`. The app
supplies its own JNI entry. Android ELF TLS requires API 29 or later. The
tested configuration uses API 35. Each runtime object owns a zero-initialized
context word per thread. The loader resolves it with TLSDESC on arm64 and
general-dynamic TLS on x86-64. Arm64 uses Armv8.0 exclusive loops for atomic
updates. Acquire applies to the load and release to the successful store.

The embedded host uses Bionic signal actions and errno. Unavailable system
calls return `-ENOSYS` before entering the app's syscall filter. The confined
open accepts a single copied leaf under a pinned directory and forces
`O_NOFOLLOW`. It refuses absolute paths, parent traversal, multi-component
paths and link following. Timed socket requests are refused. This target
does not supply a launcher, scheduling shell or process entry.

## Objects and linkage

The runtime namespace includes `hirsel_core_*`, `hirsel_embed_*`,
`hirsel_data_decode_*`, `__hirsel_settings_install`, `__hirsel_decode_bound`
and `__hirsel_default_embed`. A bare `const` gives a named, addressable
object in writable ELF or Mach-O data. Initialize a `u8` or `u64` with an unsigned
literal, or an `Inline[u64,N]` with N words or function names. The latter
use absolute 64-bit data relocations. Use `rt.global(name)` for the
object address and `rt.ptr(callback)` for a function pointer.
`rt.global_size(name)` gives the object's size in bytes at compile time,
excluding alignment padding. For a word table, divide by 8 for the entry
count. Weak objects have no fixed size because the linker can replace them.
These forms are specific to trusted runtime sources. Their owners must
synchronize writes.

Prefix `pub const` or `pub fn` with `@weak` to allow a strong definition
in another object to win at link time. A function still needs
`@private_kernel`. Archive indexes include both strong and weak exports.
For incompatible homonyms, pass `--rename=old:new` with a path input to
change a public function or C import in the emitted object and archive index.
Rename both sides of that interface. The old name must be in the runtime
namespace. The new name must be there too or start with `hirsel_`, `hpr_`,
`hpo_` or `hs_`, and must be unused.

`rt.cpuid(leaf, dst)` writes EAX, EBX, ECX and EDX as four successive
32-bit words. The subleaf is zero. On x86-64, `rt.fp_reset()` resets
the x87 and MXCSR state. `rt.process_word()` returns the address of a
zero-initialized word shared by threads in the same object.

## Declarations and calls

See the [entry points](tests/package/native/entry.hirsel), [declarations](tests/package/native/types.hirsel)
and [Linux C consumer](tests/abi.c) for runnable examples.

* Export `@private_kernel pub fn hirsel_core_NAME(...) -> u64 noalloc`.
  Helpers use `@private_kernel fn name(...) noalloc` with local binding.
  Only exports enter the archive index. Omit the result or write `-> ()` for
  void. All bodies require the marker and `noalloc`, including helpers.
* Direct calls can reference later definitions in any input. A typed import
  such as `extern fn read(fd: i32, buf: u64, n: u64) -> i64 noalloc` has no body.
  Call via `c.read(fd, buf, n)`, or `c_void.name(...)` for void. Undeclared
  C imports use the word ABI with one consistent signature. References to
  exports via `c` or `c_void` resolve within the same compilation.
* Function names are values. The bare runtime accepts only plain `nowait`
  callback types, including in extern parameters. Declare a callback as
  `fn(i32) -> i32 nowait` and call it with `f(x)` or `table.run(x)`. Fixed
  signatures support up to 64 arguments and left-to-right evaluation. There is no closure environment. See the Darwin
  exceptions below for direct variadic calls.
* System V AMD64 assigns integer arguments to six registers and scalar
  `f32` and `f64` arguments independently to eight XMM registers. Remaining
  arguments go on the stack. Integer-class aggregates up to 16 bytes use
  one or two integer registers when available and return in RAX and RDX.
  Larger aggregates and aggregates containing unaligned fields pass in
  memory and use a hidden result pointer. Homogeneous floating records up
  to 16 bytes use one XMM register per eightbyte. Pass small records that
  mix floating and other field types by pointer.
* Linux x86-64 lowers runtime functions to Hirsel IR and uses the compiler's
  optimizer, instruction selector and register allocator. Hardware primitives
  supply their own instruction sequences. After inlining, the builder keeps
  local functions reachable from exports or referenced by data, including
  callbacks. Arm64 targets still use the runtime builder's arm64 emitter.
* Use `u8`, `u16`, `u32`, `u64`, their signed `i` counterparts, and `bool`.
  Unsuffixed positive integers default to u64, negative integers to i64,
  and floats to f64. Use literal suffixes for other widths. Integer casts
  such as `rt.i32(x)` truncate and extend according to the destination.
  The body subset includes local bindings, assignment, blocks, tail results,
  `if`, `while`, short-circuit booleans, comparisons, bitwise operations,
  shifts, wrapping integer addition, subtraction and multiplication, and
  scalar floating arithmetic. An unsigned integer divides only by a nonzero
  constant, in the same time for every dividend.

## Storage and layouts

* `struct` and Hirsel `type` records have natural C layout. Use `@repr(C)`
  explicitly or `@packed` for byte alignment. A `union` overlays all members.
  `Inline[T, N]` and `Array[T, N]` store fixed-size arrays inline. Construct
  records in field order, unions with one named member, and arrays with
  `[a,b]` or `[value; count]`. Use `bytes[T]`, `rt.size_of(T)`,
  `rt.align_of(T)` and `rt.offset_of(T, field)` for layout constants.
* `type State = Closed | Ready(u64) | Failed(i32)` uses a zero-based u32 tag
  followed by a naturally aligned payload union. Constructors and exhaustive
  `match` with one arm per variant need no heap. Aggregates have value semantics.
* `rt.borrow(T, address)` and `rt.borrow_mut(T, address)` produce `Ptr[T]` and
  `MutPtr[T]` for record access. `rt.span(address, length)` and
  `rt.mut_span(address, length)` describe borrowed bytes as `Span` and
  `MutSpan`. Use `rt.ptr(value)` for an address and `rt.len(value)` for a span
  or array count. Array and span indexing traps on out-of-bounds access.
  Raw word conversion leaves the checked access path.
* `rt.stack_alloc(48, 64)` reserves an uninitialized function-local buffer.
  Both arguments must be positive static extents (literal or `bytes[T]`),
  alignment a power of two. Each site reuses its buffer across loop iterations.
  The 64 KiB fixed frame includes buffers, locals, copies and temporaries.
  No automatic stack growth or probing occurs. Never let a stack address escape.
  On arm64 a function zeroes its value slots before it returns, but not its buffers.

## Linux arm64

Run the following from the repository root after building `runtime/tests/Makefile`.

```sh
target/runtime-tools/host target/runtime-tools/driver runtime-build-arm64 target/runtime-tools/rt-build /tmp/hirsel-linux-arm64
```

The test checks ELF relocations and links a PIE with `aarch64-linux-gnu-gcc`.
The [C fixture](tests/abi.c) calls [Hirsel](tests/package/native/matrix.hirsel)
and receives callbacks with a receiver and context, spilled integer and
floating arguments, and guarded aggregate results. The same calls run on
Linux x86-64.
It runs `_Unwind_Backtrace` through three emitted frames under
`qemu-aarch64-static` (override with `QEMU_AARCH64`). If the checkout contains
`runtime/hirsel-rt-host` and `runtime/hirsel-rt-contained`, it also compares
the archive map with the source exports, checks instructions and matches
every supervisor and runtime FDE to its symbol in both static and PIE links.
Pass a checkout root as the third argument to require these integration checks
using runtime sources from that checkout.

The ELF emitter writes CALL26, page/low-12, GOT, local-exec TLS and ABS64
data relocations directly. FDEs use `DW_EH_PE_pcrel | DW_EH_PE_sdata8`
with `R_AARCH64_PREL64` for the initial PC. The Linux arm64 encoder uses LSE
for atomic updates. Linux uses AAPCS64 eight-byte stack slots and fixed
signatures. The Darwin stack packing and variadic exceptions do not apply.

Linux runtime sources use x86-64 syscall IDs. On arm64 the compiler maps
known literal IDs through `linux_arm64.hirsel`, rejecting unknown or dynamic
IDs. It loads x8 and x0–x5, emits `svc #0` and keeps the raw x0 result.
Use `rt.linux_arm64()` for UAPI layout differences such as epoll events.
New syscall mappings require an argument and structure layout check.

For a freestanding Linux executable pass `--entry=hirsel_core_NAME` after
the emit and target options. Pass that same symbol to `ld -e`. The named
public function takes no arguments, returns void and must exit the process.
Its FDE marks the return column undefined. This stops profiling at the
process root. On x86-64 the compiler also aligns the incoming stack for
ordinary calls. Leave this option off for library functions.

## ThreadSanitizer

On linux-x86_64 pass `--sanitize=thread` after the emit, target and entry
options to build runtime objects that report to ThreadSanitizer. Every
function reports its entry and exit, every plain access calls
`__tsan_readN`, `__tsan_writeN` or a range form, and every atomic runs as
`__tsan_atomicN_*` with its own memory order. Link with
`cc -fsanitize=thread`. Other modes and targets are refused.

The program that links these objects supplies three hooks:

| Hook | When the runtime calls it |
| --- | --- |
| `hirsel_tsan_switch(save, next, sp)` | Before `rt.switch_stack` leaves a stack |
| `hirsel_tsan_mmap(at, size, prot, flags, fd, offset)` | Instead of a literal `mmap` system call |
| `hirsel_tsan_munmap(at, size)` | Instead of a literal `munmap` system call |

[`tsan_edges.c`](../../runtime/hirsel-direct-shells/tests/tsan_edges.c)
defines them with TSan's fiber interface. ThreadSanitizer sees no access by
a crypto or field primitive, no TLS slot, no local that lives in the frame
and no memory that the kernel writes in another raw system call.

## Linux links

`--runtime-link` combines this builder's own Linux objects. It accepts only
the sections and relocations the emitter writes. Strong definitions replace
weak ones and duplicate strong definitions are refused. Paths are relative
to the working directory.

```sh
rt-build --runtime-link --target=linux-arm64 --emit=obj kernel.o core.o > runtime.o
rt-build --runtime-link --target=linux-arm64 --emit=program hirsel_core_main main.o > program
rt-build --runtime-link --target=linux-arm64 --emit=launcher kernel.o core.o > launcher-shell
rt-build --runtime-link --target=linux-arm64 --emit=shell > empty-shell
rt-build --runtime-link --target=linux-arm64 --emit=shell sim.names sim.abi runtime.o > sim.shell
```

`--emit=program` writes a complete position-independent program. libc starts it and
calls `ENTRY(argc, argv, envp)` as its main.

`--emit=launcher` writes the unbound Linux launcher shell, an executable at a fixed address.
The compiler's binder adds a program's code and constants to it.

`--emit=shell` writes a position-independent target shell with its
own `_start`. Without inputs it is the empty shell. `sim.names` lists the
exported slots in ascending order, one per line, and `sim.abi` holds the
Tasks ABI text. A final `loader.o` makes an Exec shell. An unfilled shell
exits 103.

A link keeps only what its entry and exports reach. A shell also keeps the
functions in [shell_marks.hirsel](../hirsel-source/shell_marks.hirsel). The
compiler reads their names from the shell to learn what it supports.

Shells and programs run on glibc 2.28 and later, whatever the build machine has. `glibc_version` in [shell.hirsel](shell.hirsel)
pins the symbol version of each import, and any other import is refused. Bind the
oldest version, never one newer than `GLIBC_2.28`. Before 2.34 the `pthread_*` imports
came from `libpthread.so.0` and `dlsym` from `libdl.so.2`, so an image that
uses them needs those libraries as well as `libc.so.6`. The empty shell needs only libc.

A shell keeps what comes from `libpthread.so.0` and then `libdl.so.2` at the end of its dynamic
tables. It names the exports that reach them in `.hirsel_thread_names` and
`.hirsel_loader_names`. When a program binds none of a library's exports, the compiler's final
link leaves the library out. Only foreign code binds one that needs `libdl.so.2`. The compiler
binds [the run entry without threads](../../runtime/hirsel-direct-shells/README.md#threads) when
a program cannot need one.

## Linux operations

* `rt.syscall(number, args...)` sign-extends signed operands, clears unused
  registers and returns the raw word. `rt.sys_errno(word)` returns a positive
  errno only for -4095 through -1 and zero otherwise. Call `rt.errno()`
  immediately after a libc sentinel to read thread-local errno through
  `__errno_location`. Only this helper adds that libc dependency.
* `rt.wipe(p, n)` and `rt.zero_volatile(p, n)` emit unconditional REP STOSB
  in source order, including for stack storage with no later reads.
* `rt.forget(depth, ymm)` clears `depth` bytes below the stack pointer that the caller of this
  function had, and every vector and general register that a call may lose. `ymm` is 1 when the
  CPU and the kernel keep YMM state. It clears the function's own frame too, so it must come
  last in a function without a result.
* On Linux, `rt.tls_set(word)` and `rt.tls_get()` use one initially zero, local-exec
  ELF TLS slot per runtime object and thread. Link into an executable with
  initialized TLS. A freestanding launcher must establish its thread pointer.
* `rt.switch_stack(save_sp_ptr, next_sp)` saves the current stack pointer to
  the first address, switches to the second, restores R15, R14, R13, R12,
  RBP and RBX from successive words, then returns through the seventh word.
  A fresh stack must leave RSP at 8 modulo 16 on entry and provide a valid
  continuation or a nonreturning entry. Both stacks must stay live. The
  primitive does not change TLS, signal masks or floating-point control state.

## AES-GCM kernels

The private runtime selects a mode once per process before expanding a key.
Mode 0 uses the portable code. Mode 1 requires AES-NI, PCLMULQDQ and SSSE3
on x86-64 or AES and PMULL on arm64. Mode 2 requires AVX2, VAES,
VPCLMULQDQ and OS support for XMM and YMM state. Call `rt.xgetbv0()` only
after CPUID reports OSXSAVE. On arm64, `rt.arm_aes()` returns the AES and
PMULL bits of Linux HWCAP shifted down by three, or 3 for Apple Silicon.

* `rt.aes_subword(word)` substitutes the four bytes of the low word.
* `rt.aes_encrypt(keys, rounds, src, dst)` encrypts one 16-byte block with
  10 or 14 rounds and consecutive 16-byte round keys.
* `rt.aes_ctr8(keys, rounds, iv, src, dst, groups)` XORs a positive number
  of 128-byte groups. The first counter is the big-endian low word of
  the 16-byte IV plus one. Both AES operations permit in-place use.
* `rt.ghash_blocks(acc, powers, src, blocks, mode)` folds a positive number
  of 16-byte blocks into a 16-byte accumulator. The accumulator and
  powers from H⁸ down to H use reflected bits within each byte.

* `rt.gcm8(keys, rounds, iv, src, dst, state)` interleaves CTR with GHASH.
  State holds the hash input pointer, positive 128-byte group count and
  16-byte accumulator. Only the accumulator changes. Hash input can be the
  source for opening or the preceding ciphertext group for sealing.

The bulk operations share the layout in `gcm_prepare`. Powers start
at byte 240 of the schedule. The x86-64 emitter reads the mode at 368,
the nibble mask and reflection table at 384 and 400, and the counter
shuffle and increment at 432 and 448. All loads use fixed offsets.

## Baseline crypto instructions

* `rt.aes_planes(q, key)` applies ShiftRows, MixColumns and AddRoundKey
  to eight transposed 64-bit planes after the portable S-box.
* `rt.chacha20(initial, output)` performs ten double rounds and feed-forward
  on a 64-byte state. Both kernels require only SSE2 or Advanced SIMD.
* `rt.chacha20_xor(state, src, dst, blocks, mode)` XORs whole blocks and advances the
  counter in the state. `src` and `dst` are equal or do not overlap.
* `rt.poly1305_blocks(state, src, blocks, mode)` adds whole blocks to the authenticator in
  `state`: r0, r1, 5 × (r1 >> 2), then the three words of h. In both, mode 1 is the result of
  `rt.avx2_supported()` and lets x86-64 take wider steps. Arm64 ignores it.
* `rt.argon2_block(out, x, y, xor_old)` combines one 1 KiB block using the
  row and column rounds of RFC 9106. A null `y` means zero, `out` may equal
  `x`, and nonzero `xor_old` includes the previous output. Direct selects
  Advanced SIMD on arm64 and checks `rt.avx2_supported()` on x86-64 before
  calling this operation. Other x86-64 processors use the scalar rounds.
  Both emitters clear their stack block and vector registers before returning.
* `rt.reverse64(x)` reverses byte order.
* `rt.add25519(dst, a, b)` and `rt.sub25519(dst, a, b)` operate limbwise
  on five radix-2⁵¹ limbs. Subtraction adds 3p before subtracting.
  `rt.mul25519(dst, a, b)` folds products modulo 2²⁵⁵ − 19 and propagates
  carries. Each input limb must be below 6 × 2⁵¹. Either input may alias
  the output. `rt.swap25519(a, b, bit)` swaps on one and retains on zero.
* `rt.field_run(arena, program, count | repeats << 32, limbs, inv, wide)` runs a
  program of modular arithmetic in the
  [field interpreter](../hirsel-source/field_emit.hirsel) that compiled code
  shares. Opcodes 9 to 12 are the six-limb P-384 forms. Opcodes 13 to 16 do on x86-64 at once
  what the plain instructions after them do elsewhere: a whole P-256 point operation or a division.
  Opcodes 17 to 26, the X25519 ladder, products modulo 2²⁵⁵ − 19, operations on Edwards points and
  sums of P-256 table entries, are only for x86-64 with a nonzero `wide`.
  Opcodes 27 to 29 are whole P-384 point operations for the same CPUs. There they and opcode 11
  leave out the division by 2³⁸⁴ when the modulus is the P-384 prime, so its constants are in
  plain form. Everywhere else they are in Montgomery form.
  A nonzero `wide` lets x86-64 use BMI2, ADX and AVX2. Arm64 ignores it.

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
| `rt.spin_hint()` | Void |
| `rt.prefetch(p)` | Void, a read hint that never faults |

Orders are literal names. Loads accept `Relaxed`, `Acquire`, `SeqCst`.
Stores accept `Relaxed`, `Release`, `SeqCst`. Read-modify-write accepts
all four plus `AcqRel`. Fences accept all except `Relaxed`. The emitter
preserves instruction order. On x86 TSO, aligned loads and non-SC stores
use MOV, SC stores use XCHG, SC fences use MFENCE, and the weaker fences
need no instruction. Locked operations give full ordering including on
CAS failure.

## Frames and Darwin arm64

All three targets emit DWARF CFI for every definition including local helpers.
The Linux x86-64 archive uses R_X86_64_PC32 fixups in .rela.eh_frame. The C
consumer checks the push, frame pointer and leave rules with readelf and
unwinds a three-function chain via _Unwind_Backtrace. A function that keeps
values in RBX or R12 to R15 saves them below RBP and has a row for each. The CFI describes
an ordinary call stack. It cannot connect independently switched stacks.

For the Darwin integration test, set `RUNTIME_ROOT` to a checkout containing
`runtime/hirsel-rt-host-darwin`. From the repository root after building `runtime/tests/Makefile`, run

```sh
target/runtime-tools/host target/runtime-tools/driver runtime-build-darwin target/runtime-tools/rt-build "$H" /tmp/hirsel-darwin "$RUNTIME_ROOT"
```

This emits both formats for the ABI and LSE fixtures and the Darwin host,
decodes every instruction with `aarch64-linux-gnu-objdump`, compares the
object and archive symbols and checks the host's complete export set. It
runs the Mach-O reader laws with the resulting directory as a read-only
fixture. Native execution requires macOS.

* Mach-O uses the project's macOS 26 target, arm64 with LSE, and the C
  leading underscore. Code references use branch, page, GOT or TLV
  relocations. Unwind references use subtractor/unsigned pairs. The
  [Hirsel reader](../hirsel-macho-input/input.hirsel) checks every output,
  including the sorted BSD ranlib and its runtime member.
* Scalar integers and addresses use x0–x7, scalar floats use v0–v7.
  Fixed stack arguments use natural alignment. Integer records through
  16 bytes use up to two registers, including packed records. Larger
  arguments use private copies and larger results use x8. On both arm64
  targets, homogeneous aggregates of one to four floats of the same width
  use one SIMD register per member, including for results. If the remaining
  SIMD registers cannot hold the full argument, it goes on the stack and
  later floating arguments go on the stack too.
* Direct imports of open, openat, fcntl and ioctl put trailing promoted
  integers and addresses on the stack. Declare one concrete signature per
  import. Other C calls require a fixed prototype. The errno helper calls
  __error. BSD syscall numbers go in x16 with up to six arguments in x0–x5.
  Carry indicates a returned errno which becomes a negative word.
* Ordered memory operations use LDAR/STLR, acquire-release LSE RMWs
  and DMB ISH. This strengthens relaxed orders. The runtime context uses
  a Mach-O thread-local variable. A suspended stack stores 16-byte pairs
  in ascending address order starting with x27/x28 through x19/x20,
  then x29/resume PC and d14/d15 through d8/d9. Keep SP 16-byte aligned.
