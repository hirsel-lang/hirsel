# native-toolchain

Pinned inputs for the Apple link stubs, the ARM64 test hosts and Valgrind.
The compiler, runtime and kits link, archive and inspect objects with Hirsel's
own tools (`rt-build`) and the GNU tools.

- `darwin/<library>.symbols`, `ios/<library>.symbols`, `linux/<library>.symbols` and
  `windows/<library>.symbols`:
  the audited FFI-3 imports for each supported library. See [Link kit](#link-kit).
- `system-libraries.json`: the libraries a package may declare.
- [system-abi.json](system-abi.json) describes the fixed desktop service calls.
- `apple-targets.json`: the Apple target records.
- `native.lock.json`: the pinned downloads.

## Desktop service catalog

Select `targets[triple]` for the calling convention and all `providers` with
the matching platform. Version 1 uses LP64 little-endian layouts, and LLP64 for Windows. `floors`
names host versions. `frame`, `graphics` and `pcm` define the shared argument
rows, transport results and callback lifetime rules. Each provider declares
its service, thread, exact system libraries and `bindings` keyed by manifest
binding ID. A binding records its local name, Hirsel header after the name,
and either a direct entry or a closed operation. Layouts are
`[sizeof, alignment, {field: byteOffset}]` for the fields the plan uses.

The `entries` keys name fixed calls, data or native operations. `Direct` and
`FixedData` carry the exact linker spelling, per triple for glibc. A data
access takes the address or loads the exported object once. `Vulkan` uses
the entry key as its literal command. `InterfaceMethod` checks the SPA
receiver and method table before calling the slot with callback data.
`ObjC` supplies the complete fixed prototype for the message send.
`CallbackOrOwner` covers trampolines, owner operations and bounded copies.
The catalog supplies declarations. It does not activate a live provider.

Only entries with an explicit `id` are packet cases. These u32 IDs are stable
within a provider. `packet.cases` gives inclusive ranges per binding.
For Vulkan, match family, name, arity and the mask implied by `shape`. The three
`memcpy` projections name the shared direct `entry`. For Metal, match
`target`, the selector (defaulting to the entry key) and `returns`, then
validate operands and receiver membership. Never infer IDs from JSON order.

Vulkan `memcpy` reads (104, mask 1) and ordinary writes (108, mask 2) require
device retirement. For a mapping used exclusively by one frame slot, wait
for that slot's fence at acquisition and send 108 with mask 2 and words
`[address, 0, byte_count, fence_token]` before the next submission. The owner
checks the live fence belongs to the mapping's device and has no outstanding
submission. The first successful scoped write binds the whole mapping to that
fence generation until unmap. The caller must keep all GPU uses of the mapping
in that slot. Other slots may still be in flight.

Each kit carries both JSON files beside the maps in `toolchain/linux`,
`toolchain/targets/aarch64-apple-darwin/system` and
`toolchain/targets/x86_64-pc-windows-msvc/system`. The Windows directory also holds
`session.o`, the window, Vulkan and WASAPI session every Windows program with System calls links.
`tools/compiler-cycle` builds it from `runtime/hirsel-direct-shells/windows`.
`tools/windows_gfx` runs it on a Windows desktop in the `windows-smoke` job. Each directory's
`lists.sha256` binds both files into the existing foreign input identity.
Run:

```sh
hirsel run tools/native-toolchain/link-kit --frozen --package-store core/vendor \
  --grant Stdout --grant Stderr \
  --grant ReadOnlyDir=tools/native-toolchain --grant ReadOnlyDir=tools/native-toolchain \
  -- check-system-abi
```

to check the catalog against source maps. Pass `--grant ReadOnlyDir=<staged>/toolchain`
as the second directory and append `--staged` to verify the packed bytes and both indexes as well.

The six added ELF functions were checked with `readelf --dyn-syms -W` on
Debian bookworm amd64 and arm64 packages `libwayland-client0 1.21.0-1`,
`libxkbcommon0 1.5.0-1` and `libpipewire-0.3-0 0.3.65-3+deb12u1`.
The PipeWire and SPA offsets come from the matching development headers.

### PipeWire registry snapshot

On both Linux targets, add `("registry_enumerate", "pipewire-0.3.registry.enumerate")`
to the `pipewire-0.3` System row. The `miniaudio/pipewire@1` header is

```hirsel
pub fn registry_enumerate(f: Foreign[pipewire.StreamService], mut out: Bytes) -> i32 waits
```

The root package uses `Foreign[miniaudio.Audio]` for the same service.
`pw_context_connect` selects the daemon at call time using PipeWire's runtime
directory and remote settings. No `Net` grant is needed. The owner waits up to
two seconds per core sync, first for globals and then for the bound `default`
metadata object if present.

Pass an initialized buffer of 20 to 1,048,576 bytes. A positive result gives
the number of bytes written. Negative results leave the buffer untouched.

| Result | Meaning |
| --- | --- |
| -1 | Connection unavailable, including an absent daemon |
| -2 | Access denied, backend failure or invalid UTF-8 |
| -3 | Invalid or short buffer |
| -4 | Scan limit exceeded |
| -5 | Sync timed out |

Read a little-endian u32 node count. Each node has a little-endian u32
global ID followed by eight strings in this order, `media.class`, `node.name`,
`node.description`, `node.nick`, `object.serial`, `audio.channels`, `audio.rate`,
`node.rate`. The snapshot includes named audio sinks and sources and their
slash subclasses. Four subject-zero metadata strings follow the nodes in
order, `default.audio.sink`, `default.audio.source`, `default.configured.audio.sink`,
`default.configured.audio.source`. Each string has a little-endian u32 byte
length followed by UTF-8 without a terminator. Missing values have length
zero. Parse the raw metadata JSON in the package to recover the `name` field.
The [catalog](system-abi.json) records the storage, event and field limits.

### WASAPI endpoints and streams

`miniaudio/wasapi@1` serves shared mode streams at 48 kHz on `x86_64-pc-windows-msvc`, from
the libraries `ole32` and `avrt`. The root package uses `Foreign[miniaudio.Audio]`, and its
headers are

```hirsel
pub fn endpoints(f: Foreign[miniaudio.Audio], mut out: Bytes) -> i32 waits

pub fn endpoint_open(
    f: Foreign[miniaudio.Audio],
    direction: u32,
    capacity: u64,
    endpoint: Bytes,
    mut status: List[i32],
) -> Option[foreign.Ptr[miniaudio.DeviceHandle]] waits
```

`endpoints` writes a little-endian u32 count and then each active endpoint: the u32 values flow
(0 plays, 1 records), default (0 or 1), channels and rate, then its identity and its name. Each
string has a u32 byte length followed by UTF-8 without a terminator. The result is the number of
bytes, or a negative HRESULT. `0x8007007a` means that the buffer is too short. A PC without
endpoints gives the count 0.

`endpoint_open` takes the direction 1 to play stereo or 0 to record mono, a ring of 1 to 480,000
frames and an identity from `endpoints`. On `None` the status holds the HRESULT: `0x80070490`
for an unknown identity, `0x80070005` when Windows refuses the microphone. The stream runs from
`wasapi.pcm.start` to `wasapi.pcm.stop` or `wasapi.pcm.release`, at the smallest period that the
endpoint offers. `push`, `pull` and `stats` follow the PipeWire rules, and `stats` returns 1 once
the endpoint is lost.

`avrt.dll` is not an import of the image. The session loads it from System32 for the thread
priority "Pro Audio" and runs without the priority where the library is absent.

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
`lib/libc/darwin/libSystem.tbd` at `bff490a2`. `tools/native-toolchain/link-kit`
checks the macOS libSystem names against it.

`tools/native-toolchain/link-kit` generates the Apple stubs without a compiler or linker.
`manifest.json` records each stub's SHA-256, source and symbol count. `digest`
is the manifest's SHA-256.

Each desktop list names its install name or soname, floor and audited symbols.
Darwin names use Mach-O spelling. A class reference lists its literal symbol,
and does not implicitly admit a metaclass. ELF names use `@@` for the default
version and `@` for a non-default version. ELF object rows give their size in bytes.
An installed link names optional stubs only when a reached archive declares them.
The libSystem and glibc runtime stubs also satisfy the runtime's own imports.
The separate audited base list excludes entry points that load libraries by name.
The [Security list](darwin/Security.symbols) is reserved for the runtime's
`Trust.System` verifier. Its CoreFoundation imports are a subset of the SDK catalog.

The [registry](system-libraries.json) supplies the desktop admission names and
install names. The Zig pin checks the curated libSystem list. On the Mac with
Xcode's **26.0** SDK selected, run this from the checkout root:

```sh
hirsel run tools/native-toolchain/link-kit --frozen --package-store core/vendor \
  --grant Stdout --grant Stderr \
  --grant Dir=tools/native-toolchain \
  --grant "ReadOnlyDir=$(xcrun --sdk macosx26.0 --show-sdk-path)" \
  -- darwin-symbols
```

This regenerates only declarable libraries. The generator checks the SDK version,
follows private and umbrella reexports, and gives direct exports of an admitted
library priority over copies found through another umbrella. It reports the unique
owner of `NSMutableData`. Use `--check` to verify the committed files byte for byte.
Commit only the generated `.symbols`.

The iOS rows (`aarch64-apple-ios`, `aarch64-apple-ios-sim`) each hold `libSystem.tbd`,
`CoreFoundation.tbd` and `Security.tbd` from `ios/<library>.symbols` (EMB-6). Both rows
take their platform and floor from the Apple target records. `libSystem` drops the macOS
symbols for operations excluded by EMB-7. The frameworks cover the iOS SecTrust verifier.
Generate both rows with:

```sh
hirsel run tools/native-toolchain/link-kit --frozen --package-store core/vendor \
  --grant Stdout --grant Stderr \
  --grant ReadOnlyDir=tools/native-toolchain --grant "Dir=$KIT" \
  -- ios-kit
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
