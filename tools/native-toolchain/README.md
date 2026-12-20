# native-toolchain

The pinned LLVM for native code is the 23.1.5 release-branch snapshot at
`a738f2737189bcc1de75c25e8cd1d4b466c9526e`, packaged on 2026-10-28.
The matching source archive and manylinux_2_28 builds are retained at
https://github.com/hirsel-lang/hirsel/releases/tag/toolchain-llvm-23.1.5.

- `llvm-23.lock`: the source archive and compiled assets, with SHA-256 and size
  checks.
- `install` prints the pinned asset URLs. `install --source` prints
  the build commands for the pinned source. `install --bolt-tools DIR` unpacks
  the verified post-link tools used to build the distribution.
- `check [--prefix DIR]`: verify the LLVM version, shared library, headers,
  X86, AArch64 and WebAssembly targets, and clang and ld.lld versions. Link and execute `fixtures/version.c` with the
  pinned tools.

- `fixtures/`: `version.c` for `check`.

- `build-static-lld DIR`, `lld-ports.patch`: build the toolchain image's
  `bin/ld.lld` (the lock's `static_lld` record). See below.
- `darwin/<library>.symbols` and `linux/<library>.symbols`: the audited FFI-3 imports
  for each supported library. See Link kit.
- `build-libllvm DIR ARTIFACTS`, `engine_llvm.py`, `engine_guard.py` build and
  measure the historical compiler engine against its pinned workloads.

## LLVM dependencies by consumer

Linux rows cover x86-64 and AArch64 unless specified. The Linux release
inventory requires `bin/ld.lld` even for a program that never starts it.
The compiler installs the linker's digest from `installed_tools` for a
cross-built host or `tools` for a local one. No Linux assembly role, link
recipe or product cache key requires an engine library or archive tools.

| Consumer and target | LLVM tools and shared libraries | Inputs and outputs |
|---|---|---|
| Direct compilation and execution, Linux | No LLVM process or library | The compiler fills the target shell using its descriptor. The executable runs with the target system ABI. |
| Direct shell producer, Linux | `ld.lld -r`, `llvm-objcopy` and the GCC driver with LLD | Combines runtime objects, fixes loader sections and links the Network, Sim and Exec shells. The compiler emits descriptors. |
| Direct shell producer, Darwin arm64 | `llvm-ar`, `llvm-nm`, `llvm-objdump` and `ld64.lld` | Builds archives with slot veneers, checks exports, relocations and imports against libSystem stubs. |
| Launcher producer, Linux and Darwin arm64 | Linux uses GNU tools. Darwin uses Clang and `ld64.lld`. | Links the entry object, launcher, platform and runtime into the launcher shell. |
| Linux to Darwin arm64 Direct link | Verified static `ld.lld -flavor darwin -adhoc_codesign` | Links the program object, Sim archive and libSystem stub. The program import stub controls allowed imports. |
| macOS arm64 host | `ld.lld`, `llvm-ar` and `llvm-objcopy` load `@rpath/libLLVM.23.1.dylib`. System `codesign` checks signatures. | The host kit retains the signed tools and dylib, runtime archives and text stubs. |
| Linux link kit producer | Bootstrap Clang, `llvm-ar` and `llvm-readelf` load stock libLLVM. Static LLD loads none. | Produces the ABI stubs, CRT objects, unwind archives and link manifest. Only the linker ships as a tool. |
| Linux link recipes including foreign archives | Static LLD | Consumes the registered runtime and kit operands, archive objects and declared system stubs. |
| Darwin foreign archive producer, Linux and macOS | Private pinned Clang, `llvm-ar`, `llvm-objcopy` and LLD with the host's tool libraries | `darwin/prepare-inputs.py` stages headers and tools separately. `foreign-archive.sh` links, limits exports and archives the object. |
| Empty shell bootstrap, Linux x86-64 | Bootstrap Clang and `llvm-readelf` with stock libLLVM, static `ld.lld` | Builds and checks libc stubs, then links the CRT and empty shell. |
| Fresh compiler driver rebuild, Linux x86-64 | No LLVM tool or shared library | The installed compiler and shell rebuild the driver from Hirsel sources. |
| SDK and runtime archive producers, desktop targets | `llvm-ar`, `llvm-nm`, `llvm-objdump`, Clang and `llvm-objcopy` where required. The Linux SDK uses GNU objcopy. | Package objects and ABI sections, inspect members, check imports and exports. |
| Pack host, precompiler and profiler producers | Clang, LLD, `llvm-nm`, `llvm-ar` and objcopy variants by target | Build helper images, rewrite entry symbols and inspect native sections. |
| Wasm32 compute kit producer | Pinned Clang, `ld.lld -flavor wasm -r` and `llvm-ar` | Builds `compute-rt.a` from bitcode and checks it against its surface. Module links use the installed linker. |
| Engine profiling and qualification, Linux | Instrumented, reference and optimized libLLVM, `llvm-profdata`, plus BOLT on x86-64 | Measures a historical compiler against the training and held-out programs. These assets stay with the producer. |

## Freestanding compute compiler tools

The distribution build installs the compute runtime archive `compute-rt.a` and
its surface `compute-rt.json` under `PREFIX/compute`. Module links use
`bin/ld.lld -flavor wasm`. To stage the inputs in a prefix that already has
the linker, run `tools/native-toolchain/build-compute-kit LLVM_PREFIX PREFIX WORK`.
`LLVM_PREFIX` holds the pinned build tools.

## Static ld.lld

The distributed `static_lld` pin contains the ELF, Mach-O and Wasm ports.
The current `build-static-lld` recipe builds the ELF, Mach-O and Wasm ports
from the locked source archive with `lld-ports.patch`. It enables the X86,
AArch64 and WebAssembly targets and builds Release without assertions,
linked `-static-pie` and stripped. It loads no library, so each link skips
the dynamic loader's work for libLLVM (about 18 M instructions per run). It is a static
PIE rather than plain `-static` because a `-static` binary's start-up registers
`.eh_frame` and libgcc then classifies every FDE (about 10 M instructions). The
product runs it as a child, and the toolchain
identity hashes it by content like every other recipe file.

To rebuild it, run `build-static-lld DIR` in the manylinux_2_28 x86-64 image
with its GCC Toolset and glibc-static installed. Upload `DIR/ld.lld` to the
`asset_pool` release under the printed asset name, then replace the
`static_lld` record in `llvm-23.lock`. Its consumers verify that asset's SHA-256 and
size before placing it as `bin/ld.lld`. Nothing rebuilds it per land.

On AArch64 run the producer in the native manylinux_2_28 container. It uses the
compiler and static PIE startup files from the same Arm GNU archive, pinned in
`native.lock.json`. Its package check links actual ELF, Mach-O and Wasm objects
before printing the `static_lld_aarch64` record.

The former LLVM 21 GitHub binary archive was static-only. `check` continues to
require a shared libLLVM; binary archives are not a fallback.

## Engine libLLVM

`build-libllvm` builds a libLLVM 23.1.5 for the compiler alone from the locked source
archive with profile guidance, ThinLTO, X86, AArch64, WebAssembly and zlib. It starts
with an IR-instrumented library,
`engine_llvm.py train`, which builds the training programs through it (every M1 program
from this repository, and the LangArena suite and documents layout family from the
hirsel-benchmarks checkout named by `HIRSEL_BENCHMARKS_DIR`, else the sibling
`../hirsel-benchmarks`), and the profile-guided link.
On x86-64, `bolt.py` instruments that link, merges profiles from the release std and cold
LangArena builds, then rewrites the original library using rustc's
x86-64 opt-dist layout options. Both instrumentation and rewriting use the
linked symbols and relocations. The engine collects counters in 16 MiB text
regions to fit the 8 GiB cap and uses one merged profile for the rewrite.
On ARM64, lld applies `--fix-cortex-a53-843419` at the final shared-library link.
The `engine` stage keeps that layout and checks the stripped library for an lld
erratum veneer. The `guard` stage checks it again before qualification.

The guard builds the training programs and four held-out ones (the graph and json
layout families and the M2b table and dispatch_cross_package workloads). It compares
the host's retained distribution build with the new engine through the same compiler.
Every warm executable must have byte-identical `.text`. The guard records each
program's instruction counts and digest, the pooled warm and cold ratios and
separate training and held-out warm ratios in `DIR/guard/guard.json`. Each
ratio is the geometric mean of candidate instructions divided by stock
instructions per program. The held-out group has its own comparison against
stock. Individual programs within the group can trade off.

`build-libllvm guard` uses the compiler, workloads, library loading and
measurement functions from `engine_llvm_guard_source`. The launching checkout's
`engine_guard.py` judges the resulting rows. The current pin (`8b13c258`)
measures warm cost once, so it gets no noise allowance. The pooled warm
ratio must be below 1 and at or below the host's previous `engine_llvm_guard`
ratio. The held-out warm ratio must be at most 1. The previous ratio applies
only to the full workload set because it was measured across that set.

A direct `engine_llvm.py guard` run in this checkout takes a second warm
measurement on each library for every program. For each group and the full
set, the spread is the product of the two libraries' geometric means of
larger over smaller warm count. Each comparison reports the band from
baseline divided by spread to baseline times spread. Values inside the
band are inconclusive and pass. Only the pooled comparisons against stock
and an optional `--previous-warm` use the full spread. The held-out comparison
uses just the four held-out pairs per library. A missing repeat fails the run.

Before training or running the guard, set `HIRSEL_MEASURE_CPU` to a CPU in
the process's affinity mask.

Build each Linux engine in the manylinux_2_28 image for its architecture.
`build-libllvm DIR ARTIFACTS bootstrap` builds the stock shared library, headers,
clang and LLVM tools. For `instr` and `opt`, set `CC` and `CXX` to the bootstrap
compilers and supply the same snapshot's lld and TableGen. The `profile-runtime`
stage installs the matching compiler-rt archive and verifies that clang can
generate a profile that llvm-profdata reads.
`bolt-tools` builds llvm-bolt, its instrumentation runtime and merge-fdata from
the optimized build tree. Upload the printed archive and update the `bolt_tools`
record in the lock. These tools are used at build time.

On Ubuntu 24.04, build the release compiler and shipping runtime at
`engine_llvm_guard_source` with `core/tools/measurement_artifacts.py`. Use its JSON as
`ARTIFACTS` and set `HIRSEL_LLVM_PROFILE_SOURCE` to that checkout. Run `train` on the
host with the instrumented library and the same snapshot's llvm-profdata. Place the
merged `llvm.profdata` in `DIR` for the container's `opt` stage. Run `engine` on the
host with the optimized library in `DIR/opt/lib`. On x86-64 also provide
`DIR/bolt-install/bin` or the verified BOLT tools on PATH, and release
compiler/runtime artifacts from the checkout whose sources will train BOLT.
Run `guard` on the staged library with the historical compiler and workloads.
It verifies the reference deb and
enforces a 2 GiB memory cgroup with no swap. Upload the qualified library under
the printed name and update the engine record in the lock. AArch64 uses the
`_aarch64` records for its build tools, engine and measured guard ratio. Its
historical compiler must use the build configuration recorded in
`guard-arm64.patch`. The workloads emit x86-64 code at that compiler revision.
The ARM guard loads the retained Debian Snapshot libLLVM 23.1.5-1 with its
pinned libxml2 and Z3 on Ubuntu 24.04. The x86 guard uses its original retained
apt.llvm.org package.

The guard's build tree places the stock library in `lib/` for Clang and
the LLVM tools. Its historical compiler loads the optimized library from
`engine/`. Neither directory is needed by the Linux Direct compiler.

## Linux ARM64 producer inputs

Run `build-libllvm DIR /dev/null bootstrap` and `build-static-lld DIR` on
Ubuntu 24.04 ARM in the native manylinux_2_28 container. The bootstrap archive
contains the stock library, clang, headers and LLVM tools. The static linker
uses the pinned native Arm GNU compiler and static PIE sysroot. Its producer
checks an ELF, Mach-O and Wasm link before printing the asset record.

On the Ubuntu 24.04 ARM measurement host, `build-libllvm DIR /dev/null reference`
extracts the retained Debian Snapshot libllvm23 23.1.5-1 and its pinned
libxml2 and Z3 dependencies. apt.llvm.org rotated the matching ARM package out
of its Noble archive. The x86-64 comparator still uses its retained
apt.llvm.org package. The comparator runs on the measurement host. The
bootstrap and linker run at glibc 2.28.

## Darwin host

A Mac-hosted compiler uses the `darwin_llvm` archive, built from the same
pinned source by `build-libllvm-darwin DIR` on an Apple Silicon Mac with the
Xcode command line tools, cmake and ninja. It holds `lib/libLLVM.23.1.dylib`
(named `@rpath/libLLVM.23.1.dylib`, no search path of its own), its
`libLLVM-23.dylib` alias, `bin/ld.lld` with the ELF and Mach-O ports of lld,
`bin/llvm-config`, `bin/llvm-ar`, `bin/llvm-objcopy`, `bin/llvm-objdump` and
the `llvm` and `llvm-c` headers.
Each tool loads the dylib through its one search path, `@loader_path/../lib`, so the
installer can copy `bin/ld.lld` and `lib/libLLVM.23.1.dylib` from this prefix
into an installation unchanged. The build is a plain Release (no profile, LTO
or BOLT) whose minos is the link kit's `DARWIN_FLOOR`; it checks each Mach-O's
loaded libraries (libSystem, libc++ and libz only), search paths, minos and ad
hoc signature, and that no build path is left in ld.lld or the dylib. A Mac build
pairs this archive with clang, its resource directory and `ld64.lld` from the
upstream LLVM macOS arm64 release pinned as `darwin_clang`. C-driver links use
the macOS SDK for system headers and libraries.

## Publishing LLVM build inputs

Create each `toolchain-llvm-*` release from its existing tag with
`gh release create "$tag" --verify-tag --prerelease --latest=false`. Upload the
pinned assets to that release. The tag keeps its direct download URLs, while
GitHub excludes the release from its latest-release endpoint.

## Additional native inputs

`native.lock.json` pins Arm GNU 14.3.Rel1 (including its Linux sysroot), Debian's
static AArch64 qemu, Ubuntu's Valgrind 3.22.0 with a matching libc 2.39 loader and
debug symbols, Ubuntu noble's git 2.43 and the link kit inputs, each by SHA-256 and
byte size.

The release named by `asset_pool` in `llvm-23.lock` retains the Debian and Ubuntu
packages used by qemu, Valgrind and the link kit. When updating a distro pin,
verify the package's SHA-256 and byte size, upload it under its original
basename, then put the release download URL and the verified values in
`native.lock.json`. Use Debian or Ubuntu snapshots to recover pinned versions
that disappear from the distro mirrors. Keep existing release assets available
for older commits.

## Link kit

`native.lock.json`'s `link_kit` pins the inputs of the link kit
(`link_kit.py`),
used for links from an installed compiler:

- Debian's glibc 2.28-10+deb10u1 `libc6` and `libc6-dev` and Linux 4.19
  `linux-libc-dev` for amd64 and arm64, plus the amd64 glibc 2.36 static archives,
  retained in the asset pool;
- LLVM 23.1.5's `libunwind` and `compiler-rt` from its combined source archive;
- Zig's `lib/libc/glibc/abilists` and `lib/libc/darwin/libSystem.tbd` at `bff490a2`.

The installed compiler links ordinary Linux images as static PIE. The static
startup objects (`rcrt1.o`, `crti.o`, `crtn.o`) and libc archives come from
Debian 2.36-9+deb12u14 on x86-64 and the Arm GNU Toolchain 14.3.rel1 sysroot
on arm64. The link uses PIC inputs and the static LLVM unwinder. It roots
`__cxa_thread_atexit_impl` because Rust std references it weakly. Images
whose closure includes an FFI-3 native archive use the dynamic recipe.
Contained Wasm adds no native archive to that closure.

For the dynamic recipe the kit holds `Scrt1.o`, `crti.o`, `crtn.o` and `libc_nonshared.a`
from glibc 2.28 unchanged; stub DSOs for libc, libm, libpthread, libdl, librt,
libutil, libresolv and the loader generated (Zig's `.symver` technique) from
the 2.28 libraries' public versioned symbols with their kinds, sizes, bindings
and default versions, cross-checked against abilists; `crtbeginS.o`/`crtendS.o`
from compiler-rt's `crtbegin.c`/`crtend.c`; and a static `libunwind.a` built with
LLVM's own static configuration against the 2.28 headers. `manifest.json`
records each file's SHA-256, source and flags, the clang and lld versions and
the SHA-256 of `ld.lld`; `digest` (the manifest's SHA-256) is the
kit's identity and enters every build ID. The runtime archive's own
`compiler_builtins` provides every compiler builtin, and the kit supplies the C unwind personality for static glibc.

Each desktop list names its install name or soname, floor and audited symbols.
Darwin names use Mach-O spelling. A class reference lists its literal symbol,
and does not implicitly admit a metaclass. ELF names use `@@` for the default
version and `@` for a non-default version. ELF object rows give their size in bytes.
An installed link names optional stubs only when a reached archive declares them.
The libSystem and glibc runtime stubs also satisfy the runtime's own imports.
The separate audited base list excludes entry points that load libraries by name.
Security is a runtime input for Trust.System and has no audited list.

The [registry](system-libraries.json) supplies the desktop admission names and
install names. The Zig pin checks the curated libSystem list. On the Mac with
Xcode's **26.0** SDK selected, run this from the checkout root (uv supplies PyYAML):

```sh
uv run --script tools/native-toolchain/darwin_symbols.py --sdk "$(xcrun --sdk macosx26.0 --show-sdk-path)"
```

This regenerates only declarable libraries. The generator checks the SDK version,
follows private and umbrella reexports, and gives direct exports of an admitted
library priority over copies found through another umbrella. It reports the unique
owner of `NSMutableData` and links literal arm64 references to `_realpath`,
`_realpath$DARWIN_EXTSN`, and `_umask` without rewriting libSystem. Use `--check` to verify the committed files
byte for byte. Commit only the generated `.symbols`.

`:glibc_floor` unpacks the same `libc6` packages as
`<triple>/` loader and library directories for running executables at the
floor through that loader (never a link input).

The iOS rows (`aarch64-apple-ios`, `aarch64-apple-ios-sim`) each hold `libSystem.tbd`,
`CoreFoundation.tbd` and `Security.tbd` from `ios/<library>.symbols` (EMB-6). Both rows
take their platform and floor from the Apple target records. `libSystem` drops the macOS
symbols for operations excluded by EMB-7. The frameworks cover the iOS SecTrust verifier.
For each variant, generate the SDK-link fixture from a built kit:

```sh
python3 tools/native-toolchain/link_kit.py symbol-fixture \
  --llvm "$LLVM" --kit "$KIT" --target "$TRIPLE" --output "$OBJECT"
```

The object has a retained reference to every export. Link it as a dylib with the
variant's iOS SDK and both frameworks to check the lists against Apple (EMB-9).

Valgrind's declared libc/debug dependency is included in its input tree.
The proof's C executable selects that loader and library directory, and
Valgrind finds the matching symbols beside each ELF in its standard `.debug/`
directory, by the original debuglink and build ID. Absolute
Debian usrmerge links are resolved inside the archive namespace before copying;
the unpack host's loader can never satisfy one of those links.
