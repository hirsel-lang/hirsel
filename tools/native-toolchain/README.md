# native-toolchain

The pinned LLVM for native code is the 23.1.5 release-branch snapshot at
`a738f2737189bcc1de75c25e8cd1d4b466c9526e`, packaged on 2026-10-28.
The matching source archive and manylinux_2_28 builds are retained at
https://github.com/hirsel-lang/hirsel/releases/tag/toolchain-llvm-23.1.5.

- `llvm-23.lock`: the source archive and compiled assets, with SHA-256 and size
  checks.
- `build-static-lld DIR`, `lld-ports.patch`: build the toolchain image's
  `bin/ld.lld` (the lock's `static_lld` record). See below.
- `darwin/<library>.symbols` and `linux/<library>.symbols`: the audited FFI-3 imports
  for each supported library. See Link kit.
- `build-libllvm DIR bootstrap`: build the pinned Clang and LLVM tools with their
  stock libLLVM (the lock's `bootstrap_llvm` records).

## LLVM dependencies by consumer

Linux rows cover x86-64 and AArch64 unless specified. Ordinary Linux kits
contain the Direct compiler, prepared shells and their descriptors. They
ship without LLVM tools, shared libraries, link recipes, link kits or a
Compute runtime. Darwin hosts install their own signed tools and text stubs.
The bootstrap, cross-link and foreign archive builders use separate inputs.

| Consumer and target | LLVM tools and shared libraries | Inputs and outputs |
|---|---|---|
| Direct compilation and execution, Linux | No LLVM process or library | The compiler fills the target shell using its descriptor. The executable runs with the target system ABI. |
| Direct shell producer, Linux | `ld.lld -r`, `llvm-objcopy` and the GCC driver with LLD | Combines runtime objects, fixes loader sections and links the Network, Sim and Exec shells. The compiler emits descriptors. |
| Direct shell producer, Darwin arm64 | `llvm-ar`, `llvm-nm`, `llvm-objdump` and `ld64.lld` | Builds archives with slot veneers, checks exports, relocations and imports against libSystem stubs. |
| Launcher producer, Linux and Darwin arm64 | Linux uses GNU tools. Darwin uses Clang and `ld64.lld`. | Links the entry object, launcher, platform and runtime into the launcher shell. |
| Linux to Darwin arm64 Direct link | Verified static `ld.lld -flavor darwin -adhoc_codesign` | Links the program object, Sim archive and libSystem stub. The program import stub controls allowed imports. |
| macOS arm64 host | `ld.lld`, `llvm-ar` and `llvm-objcopy` load `@rpath/libLLVM.23.1.dylib`. System `codesign` checks signatures. | The host kit retains the signed tools and dylib, runtime archives and text stubs. |
| Linux link kit producer | Bootstrap Clang, `llvm-ar` and `llvm-readelf` load stock libLLVM. Static LLD loads none. | Produces the ABI stubs, CRT objects, unwind archives and link manifest. The producer keeps these inputs separate from the ordinary kit. |
| Specialist Linux links including foreign archives | Static LLD | Consumes the registered runtime and kit operands, archive objects and declared system stubs. |
| Darwin foreign archive producer, Linux and macOS | Private pinned Clang, `llvm-ar`, `llvm-objcopy` and LLD with the host's tool libraries | `darwin/prepare-inputs.py` stages headers and tools separately. `foreign-archive.sh` links, limits exports and archives the object. |
| Empty shell bootstrap, Linux x86-64 | Bootstrap Clang and `llvm-readelf` with stock libLLVM, static `ld.lld` | Builds and checks libc stubs, then links the CRT and empty shell. |
| Fresh compiler driver rebuild, Linux x86-64 | No LLVM tool or shared library | The installed compiler and shell rebuild the driver from Hirsel sources. |
| SDK and runtime archive producers, desktop targets | `llvm-ar`, `llvm-nm`, `llvm-objdump`, Clang and `llvm-objcopy` where required. The Linux SDK uses GNU objcopy. | Package objects and ABI sections, inspect members, check imports and exports. |
| Pack host, precompiler and profiler producers | Clang, LLD, `llvm-nm`, `llvm-ar` and objcopy variants by target | Build helper images, rewrite entry symbols and inspect native sections. |
| Wasm32 compute kit producer | Pinned Clang, `ld.lld -flavor wasm -r` and `llvm-ar` | Builds `compute-rt.a` from bitcode and checks it against its surface. Module links use the Compute toolchain’s linker. |

## Freestanding compute compiler tools

The Compute kit installs the runtime archive `compute-rt.a` and
its surface `compute-rt.json` under `PREFIX/compute`. Module links use
`bin/ld.lld -flavor wasm`. To stage the inputs in a prefix that already has
the linker, run `tools/native-toolchain/build-compute-kit LLVM_PREFIX PREFIX WORK`.
`LLVM_PREFIX` holds the pinned build tools.

## Static ld.lld

The `static_lld` pin contains the ELF, Mach-O and Wasm ports.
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

## Linux ARM64 producer inputs

Run `build-libllvm DIR bootstrap` and `build-static-lld DIR` on
Ubuntu 24.04 ARM in the native manylinux_2_28 container. The bootstrap archive
contains the stock library, clang, headers and LLVM tools. The static linker
uses the pinned native Arm GNU compiler and static PIE sysroot. Its producer
checks an ELF, Mach-O and Wasm link before printing the asset record.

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

The `link_kit` section of `native.lock.json` pins the inputs used by
`link_kit.py` for specialist links.

- Debian's glibc 2.28-10+deb10u1 `libc6` and `libc6-dev` and Linux 4.19
  `linux-libc-dev` for amd64 and arm64, plus the amd64 glibc 2.36 static archives,
  retained in the asset pool;
- LLVM 23.1.5's `libunwind` and `compiler-rt` from its combined source archive;
- Zig's `lib/libc/glibc/abilists` and `lib/libc/darwin/libSystem.tbd` at `bff490a2`.

The static PIE recipe uses the following Linux inputs. The static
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
kit's identity for links that use it. The runtime archive's own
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
