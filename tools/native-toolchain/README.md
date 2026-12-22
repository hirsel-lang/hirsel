# native-toolchain

Pinned inputs for the Apple link stubs, the ARM64 test hosts and Valgrind.
The compiler, runtime and kits link, archive and inspect objects with Hirsel's
own tools (`rt-build`) and the GNU tools.

- `darwin/<library>.symbols`, `ios/<library>.symbols` and `linux/<library>.symbols`:
  the audited FFI-3 imports for each supported library. See [Link kit](#link-kit).
- `system-libraries.json`: the libraries a package may declare.
- `apple-targets.json`: the Apple target records.
- `native.lock.json`: the pinned downloads.

## Additional native inputs

`native.lock.json` pins the AArch64-hosted Arm GNU 14.3.Rel1 (including its Linux sysroot), Debian's
static AArch64 qemu, Ubuntu's Valgrind 3.22.0 with a matching libc 2.39 loader and
debug symbols, Ubuntu noble's git 2.43 and the input for Apple stubs, each by SHA-256 and
byte size.

The release in the qemu and Valgrind download URLs retains the Debian and Ubuntu
packages used by qemu and Valgrind. When updating a distro pin,
verify the package's SHA-256 and byte size, upload it under its original
basename, then put the release download URL and the verified values in
`native.lock.json`. Use Debian or Ubuntu snapshots to recover pinned versions
that disappear from the distro mirrors. Keep existing release assets available
for older commits.

## Link kit

The `link_kit` section of `native.lock.json` pins Zig's
`lib/libc/darwin/libSystem.tbd` at `bff490a2`. `link_kit.py` checks the macOS
libSystem names against it.

`link_kit.py` generates the Apple stubs without a compiler or linker.
`manifest.json` records each stub's SHA-256, source and symbol count. `digest`
is the manifest's SHA-256.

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
owner of `NSMutableData` and looks up `_realpath`, `_realpath$DARWIN_EXTSN` and
`_umask` in the running libSystem, so it needs an Apple Silicon Mac. Use `--check` to
verify the committed files byte for byte. Commit only the generated `.symbols`.

The iOS rows (`aarch64-apple-ios`, `aarch64-apple-ios-sim`) each hold `libSystem.tbd`,
`CoreFoundation.tbd` and `Security.tbd` from `ios/<library>.symbols` (EMB-6). Both rows
take their platform and floor from the Apple target records. `libSystem` drops the macOS
symbols for operations excluded by EMB-7. The frameworks cover the iOS SecTrust verifier.
Generate both rows with:

```sh
python3 tools/native-toolchain/link_kit.py "$KIT"
```

`$KIT/$TRIPLE.references` is a linker response file that requires every stub
export. Pass `@$KIT/$TRIPLE.references` to Apple's `ld -dylib` with the
variant's iOS SDK, `-lSystem` and both frameworks. The link fails if Apple does not export a
listed name (EMB-9).

Valgrind's declared libc/debug dependency is included in its input tree.
The proof's C executable selects that loader and library directory, and
Valgrind finds the matching symbols beside each ELF in its standard `.debug/`
directory, by the original debuglink and build ID. Absolute
Debian usrmerge links are resolved inside the archive namespace before copying;
the unpack host's loader can never satisfy one of those links.
