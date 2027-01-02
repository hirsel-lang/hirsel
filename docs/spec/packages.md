# Packages, workspaces and the lock

A package has the identity `name@major` (PROG-1). The tool resolves the manifest
(`hirsel.hdata`) and derives the workspace lock (`hirsel.lock`) before name resolution.
The compiler receives the sources and exact dependencies of each resolved package.
Lock flags govern whether a command proceeds. An accepted program has one meaning
([PROG-6](programs.md#prog-6-one-meaning)).

A library root identifies source. The release root R identifies the assembled executable.
[Registry](registry.md) owns named selection, witnessed release status and publication.

## 1. Canonical library content

A **published library** is one package's canonical content, its **encoding** `C`, and its
**library root** `P = H("hirsel.library-root.v1", C)`. `H(d, x)` is PROG-10's: SHA-256 over
`d` and then `x`, each preceded by its byte length as an 8-byte little-endian number. A root
is written `sha256:` followed by its 32 bytes as 64 lower-case hex digits. A root is full
SHA-256 and is never shortened.

**Package names.** A package name has one of three forms:

- a **scoped name**, `HOST/NAME` or `HOST/TENANT/NAME`. Hirsel restricts a DNS
  host to two to 127 labels joined by `.`, at most 253 bytes. Each label has
  1 to 63 bytes of `[a-z0-9-]`, does
  not start or end with `-`, and the last label is not all digits, so no IP address is a host.
  `TENANT` is 1 to 64 bytes of `[a-z0-9-]` that do not start or end with `-`: one path segment
  that a forge host gives an owner (`github.com/acme`). `NAME` is `[a-z][a-z0-9_]*` and at
  most 64 bytes. Every letter is lower case, so the spelling is the normal form and no two
  spellings name one package. The whole name is at most 255 bytes;
- a **local name**, `local/NAME`, with `NAME` as above. `local` has no `.`, so it is never a
  host. A local package is only ever a workspace member: it is never packed, never published
  and never decoded from `C` (sections 6 and 7);
- a **bare name**, `NAME` alone, which is a toolchain package's ([HDATA](hdata.md#dependency-bindings)). A package
  outside the toolchain never has a bare name.

A name never contains `@`, so the identity `name@major` and every path that starts with it
split at the first `@`: `acme.dev/json@1/json/parse` is package `acme.dev/json`, major 1,
module `json`, item `parse` (PROG-1). Test-run keys, affected-test queries and
foreign grants use that same split. PROG-9 defines the on-disk path escaping.

**Versions.** Every package has a **version** `MAJOR.MINOR.PATCH[-PRE]`, written in its
manifest ([HDATA](hdata.md#package-fields)). `MAJOR`, `MINOR` and `PATCH` are decimal numbers from 0 to 4294967295
without leading zeros. `PRE`, a prerelease, is one or more identifiers joined by `.`, each
1 to 64 bytes of `[0-9A-Za-z-]`, and an identifier of digits alone has no leading zero; the
whole prerelease is at most 255 bytes. There is no build metadata (`+…`). Versions are
ordered by [Semantic Versioning 2.0.0 §11](https://semver.org/#spec-item-11).
The identity's major is `MAJOR`. The version, including its prerelease, enters `C`.

**Published API compatibility.** A publication compares the checked public API
surface with the previous release of the same package name. An unchanged
surface permits a patch release. Added exports require a minor release for
`1.y.z` and later. A changed or removed export requires a major release for
`1.y.z` and later. For `0.y.z`, the minor number is the compatibility line, so
any API contract change starts a new minor line. A patch in the same `0.y`
line must retain the exact checked API surface. Invalid or unsupported API
surfaces are refused. The first release has no earlier surface and may use
`0.y.z`, including the normal `0.1.0` package scaffold.

**Encoding.** In `C`, a number is unsigned LEB128 with no redundant byte, and a text is its
byte length as such a number followed by its UTF-8 bytes. `C` holds, in order:

1. the encoding version, the number 7 or 8 (below);
2. the package's minimum Hirsel: `MAJOR`, `MINOR` and `PATCH` as numbers. Every later
   encoding version keeps items 1 and 2 at these positions;
3. the package's name, a text, then its version: `MAJOR`, `MINOR` and `PATCH` as numbers and
   `PRE` as a text, empty for none;
4. its charge policy (PROG-1), the text `charge-v1`, then its normalized comptime
   `steps`, `bytes`, `activations`, and `package_steps` as four unsigned numbers;
5. its **bindings**: their count, then each binding, sorted by alias bytewise. A binding is
   the **alias** its sources name the dependency by (a text), the dependency's package name (a
   text) and major (a number), then a tag:
   - `0`, a toolchain package, with nothing after it;
   - `1`, an **exact** binding, followed by the dependency's 32-byte library root;
   - `2`, a **floor** binding, followed by the dependency's 32-byte **tested root**, then
     the **bound version**'s `MINOR` and `PATCH` as numbers. Its `MAJOR`
     is the binding's major, and a bound version never has a prerelease;
6. its **files**: their count, then each file, sorted by path bytewise. A file is its path (a
   text), its module path (the number of components, then each component as a text), and its
   bytes (their length as a number, then the raw bytes);
7. its **foreign modules** ([FFI-2](foreign.md#ffi-2-foreign-modules)): their count, then each.
   One is its module path, encoded as in item 6, its symbol prefix (a text) and its
   containment tag. Tag `0` (native) is followed by its thread declaration, one byte as in the
   foreign leaf ([FFI-3](foreign.md#ffi-3-archives-are-admitted-by-their-pin-before-linking)),
   and its archive rows: their count, then each
   row, as the target (a text), the file's path (a text), the 32-byte pin, its system
   libraries (their count, then each name as a text, in strictly ascending order), and the
   archive's bytes (their length as a number, then the raw bytes). Tag `1` (Wasm) is followed by its
   module row: the file's path (a text), the 32-byte pin, the module's bytes (their length
   as a number, then the raw bytes), and its import bindings
   ([FFI-11](foreign.md#ffi-11-a-wasm-module-is-admitted-by-its-pin-and-its-shape)):
   their count, then each as the namespace (a text) and the bound module path, encoded as in
   item 6, in strictly ascending bytewise order of namespace. Tag `3` carries the
   same row followed by the non-default host declaration in FFI-16 order,
   encoding layout and byte cap as numbers. Tag `4` (native with bundle libraries) is tag `0`
   with each row's system libraries followed by its bundle libraries: their count, then each,
   in strictly ascending order of path, as the path (a text), the number of its symbols, and
   each symbol as a text in strictly ascending order. A module uses tag `4` exactly when one of
   its rows lists a bundle library. Tag `5` (`System`) carries the thread byte and counted
   target table of [FFI-9](foreign.md#ffi-9-foreign-code-in-addresses-and-revisions). Tag `6`
   (`System` with bundle libraries) is tag `5` with each row's system libraries followed by its
   bundle libraries, as in tag `4`. A module uses it exactly when one of its rows lists one.
   This provider contributes no file path, pin or archive bytes.
   Only Wasm modules may use an empty prefix, which need not be unique.
8. its **assets**, encoded as a count followed by rows in strictly increasing bytewise
   path order. Each row holds the path as text and the byte length as a number followed
   by the raw bytes. The count is mandatory, including zero. In encoding 7, EOF follows
   this item;
9. in encoding 8 only, its **extension**, after which EOF follows:
   - its `Open` alias, a text: the alias of the driver's client, empty when the package is
     not a driver. It is an alias as below and never one of the package's bindings;
   - its **header declarations**, framed as a byte length followed by the bytes: the provider
     inputs, then the provider operations, each a count followed by its rows in canonical
     order, then the provider protocol, `0` for none or `1` followed by the protocol;
   - for a driver only, its entry: `0` (process), `1` (hosted) followed by the hosted key (a
     text) and either `0` or `1` and the producer's module path, encoded as in item 6, or
     `2` (exports only); then its host protocol, `0` for none or `1` followed by the
     provider (a text), its version (a number) and its client references (their count,
     then each as a key, a text, and a module path, in strictly ascending order of key);
     then its exports (their count, then each as its key, a text other than empty or
     `main`, its call, `0` Public or `1` Host, the function's module path and its name, a
     text, in strictly ascending order of key).

**Which encoding.** A package has exactly one encoding. It is 8 when the package is a
driver or declares provider inputs, provider operations or a provider protocol. Every
other package, including an application that only selects a driver, is encoding 7, byte
for byte as above: the selection lives in its program settings, outside `C`. Encoding 7
has no item 9, so extension bytes after item 8 are trailing bytes, and a decoder refuses
encoding 8 that carries neither a driver nor a declaration.

Foreign modules are in strictly ascending order of module path, compared component by
component, each component by its UTF-8 bytes bytewise, and a path that is a proper prefix of
another first. The framed bytes are never compared: `aa` comes before `b`, although the frame
of `b` is the smaller byte string. A module's rows are in strictly ascending order of target
bytewise. Bindings and files are likewise strictly ascending, so no two are equal.

`core@1` is implicit and never encoded as a binding. Tag `0` records a toolchain
package's major without a root. Its content enters reuse keys through the toolchain identity.

**Aliases.** An alias is `[a-z][a-z0-9_]*`, at most 64 bytes, and never `core`. Sources name a
dependency only by its alias (`json.parse(…)`), so the alias enters `C` and two packages that
both call their dependency `json` can bind two different packages by it. Two aliases of one
package may bind the same identity, and then they name one package: its types are one set of
types whichever alias a source uses, because a definition's identity is its package's name,
never the alias (PROG-1). Bindings of one identity under two aliases carry the same tag, root
and bound version.

**Exact and floor bindings.** An exact edge pins the root against which the
library was checked. A floor records its tested root and that root's version.
Section 5 specifies which substitutes a floor accepts, including the minor
boundary for major zero. Offline `pack` writes exact edges. Only a release
logged under its version can supply a floor when publishing
([registry admission](registry.md#2-compiler-admission)). Decoders accept
both binding tags from any source.

**Inventory.** Include exactly the resolved `sources`, `assets` and `foreign` artifacts for all
targets, with their original bytes and module assignments. When `sources` or `tests.sources`
uses glob or exclusion patterns, expansion resolves them deterministically into a bytewise-sorted
concrete file list before hashing or encoding `C` (and pins that list with SHA-256 content digests
in `hirsel.lock`, §8). Test-only files are excluded even when they join a library module. Expand
inherited values (§4) and encode member bindings by root (§6). Only the manifest fields in items
2–9 enter `C`. Permissions, timestamps, ownership, unlisted or ignored files, and directory
enumeration order have no effect.

**Companion files.** `Package.assets: Option[List[String]]` lists literal package-relative
paths. Omission, `None` and `Some([])` encode the same empty inventory. Each file counts
once, even when two files have identical bytes. Listing a path twice fails. A package
still needs at least one source. Assets require Hirsel 0.6.0 or later. Any normalized
relative path is valid, including `db/init.sql`, `model.onnx` and `data`. The compiler
treats contents as opaque. An asset supplies no module, FFI row, authority, grant
or route. The root P covers every path and byte.
Changing the list order has no effect. Consumers review scripts as code running with
the app origin's rights. Static responses follow [HTTP-14](http.md#http-14-static-asset-manifest).

**Path rules.** A listed path is relative to the package
directory. A normalized relative path consists of one or more UTF-8 components
joined by `/`. Reject empty, `.` and `..` components, drive prefixes, backslashes,
C0 and C1 controls, DEL and bidirectional controls. Each component is at most
255 bytes and the whole path at most 1024 bytes. Source and foreign file components
also match `[A-Za-z0-9_][A-Za-z0-9_.-]*`. A source path ends in
`.hirsel` and an archive path in `.a`. The listed paths of one package, sources, foreign files and assets
together, form one **tree**, compared after ASCII lower-casing: no two paths are equal, no
path is a proper component prefix of another (so `a.hirsel` cannot also be the directory of
`a.hirsel/b.hirsel`), and two paths that share a directory component after lower-casing spell
it identically. Each file belongs to one row across all targets. Names such as `CON`
and components ending in a dot are allowed. A module path is one or more identifiers
([syntax](syntax.md)), separated by `.` in the manifest.

**Source globs and module derivation.** Each entry `(key, module)` in `sources` or `tests.sources`
is one of:
- a **literal path** (`("src/foo.hirsel", "foo")` or `("src/foo.hirsel", "")`), with either an
  explicit dotted module path or `""` to derive the module path from the layout;
- a **glob pattern** containing `*`, `**`, or `?` (`("src/**/*.hirsel", "")`), which must map to `""`;
- an **exclusion pattern** prefixed with `!` (`("!src/gen/**", "")`), which must map to `""`.

Patterns match package-relative `/`-separated paths in gitignore style: `*` matches any sequence
of non-`/` bytes, `?` matches one non-`/` byte, and `**` matches zero or more path segments.
Exclusion rules apply in manifest order and may be overridden by a later matching inclusion or
literal entry.

Glob traversal reads `.gitignore` files inside the package directory (root and nested, honoring
`#` comments, blank lines, trailing `/` directory rules, anchoring, and `!` negation) and always
skips hidden dot-entries (`.git`, `.hirsel*`, and any component starting with `.`). Explicit
literal entries bypass `.gitignore` and override any glob-derived module for the same path.

When `module` is `""`, the module path is derived deterministically from the file's normalized
package-relative path: strip the trailing `.hirsel`, strip a leading `src/` (for `sources`) or
`tests/` (for `tests.sources`), join the remaining path components with `.`, and require every
segment to be a valid Hirsel identifier (e.g. `src/main.hirsel` -> `main`, `src/a/b.hirsel` ->
`a.b`, `tests/foo.hirsel` -> `foo`).

Glob expansion sorts the resolved files **bytewise** by normalized path and refuses:
- empty match in `sources` (a package must still resolve at least one production source);
- ASCII case collisions (between files or directory components) and file/directory prefix conflicts;
- symbolic links that escape the package root, symlink cycles, broken symlinks, and non-regular
  files matching a glob or traversal path;
- module-path collisions (naming both files; two files may share one module only when both have
  explicit non-empty module mappings in the manifest).

`hirsel new` and `hirsel init` emit standard glob defaults (`sources: [("src/**/*.hirsel", "")]`
and `tests.sources: [("tests/**/*.hirsel", "")]`) along with a matching pinned `hirsel.lock`.

**Reading member files.** Resolve the manifest, sources, assets and foreign artifacts relative
to the opened package directory. Resolve a member directory relative to the opened
workspace root. Every component, including the target of a symbolic link, must stay
within that boundary throughout the walk, even during concurrent renames. Refuse a
host that cannot establish containment relative to the held directory.

Refuse symbolic links in any component of an asset path in a checkout or Git snapshot.
For other inputs, resolve a relative link from its parent directory. Reject an absolute target. Split on
`/`, skip empty and `.` components, and interpret `..` as the walk's parent. A trailing
`/` requires a directory. Exceeding the link traversal limit counts as a loop. A listed
file must resolve to an existing regular file. Use its bytes under the listed name.
`member:<dir>` identifies the member actually opened.

Capture the manifest and each listed input once. Checking, root computation, packing,
test configuration, linking and diagnostics all use those same bytes, even if the
file changes during the command. The directory convention (§2) also captures once,
but its source links may point outside the directory.

**Limits.** The content byte limit applies to every `C`. Producers check the combined
file, asset and foreign archive row limit before encoding or computing a root. Decoders
enforce the same limits. The [settings table](#package-settings) gives the values.

**Decoding.** A reader accepts `C` only when it is the encoding of a package that a valid
effective manifest describes, with every binding a tag 0, an exact root or a floor. It applies the same checks
to every `C`, whether it comes from an archive's head, an archive's other entry or the package
store. It refuses, and its first failure is reported in these words:

| refused | first decoding failure |
|---|---|
| an encoding version below 7 | `unknown version <n>; use a release packed by Hirsel 0.6.0 or later` |
| an encoding version above 8 with a satisfied minimum | `unknown version <n>` |
| an encoding 8 with an empty `Open` alias and no header declarations | `encoding 8 carries no Open alias or header declarations` |
| an `Open` alias outside the alias form or `core` | `bad Open alias "<alias>"` |
| an `Open` alias that is also a binding's alias | `Open alias <alias> is also a closed binding` |
| header declarations that are not in their canonical encoding | `bad header declarations: <reason>` |
| a minimum below the [minimum base](#minimum-hirsel) | `bad minimum <min>` |
| a number with a redundant byte, or above its range (a major, minor or patch above 4294967295) | `bad number at byte <offset>` |
| a text that is not UTF-8 | `bad text at byte <offset>` |
| a package name that is not a scoped name (a local or bare name included); a binding's package name that is neither a scoped name nor a bare name the toolchain supplies | `bad package name "<name>"` |
| a prerelease outside the version grammar | `bad version "<version>"` |
| a charge policy other than `charge-v1` | `unknown charge policy "<text>"` |
| an alias outside `[a-z][a-z0-9_]*`, over 64 bytes, or `core` | `bad alias "<alias>"` |
| a binding of `core`; a tag above 2; a tag 0 on anything but a toolchain package at the major the toolchain supplies; a tag 1 or 2 on a bare name; a binding of the package's own identity | `bad binding <alias> = <name>@<major>` |
| two bindings of one identity that differ in tag, root or bound version | `bindings of <name>@<major> differ` |
| bindings, files, foreign modules or rows out of order or repeated | `<part> out of order at <the later item>`, with part `bindings`, `files`, `foreign modules`, `archive rows`, `import namespaces`, `protocol references` or `driver exports` |
| asset paths out of order | `assets out of order at <path>` |
| asset count or raw byte limit exceeded | `over the limit of 64 assets` or `over the limit of 1048576 asset bytes` |
| no files | `no files` |
| a path or module path that breaks the rules above, including the tree rule | `bad path "<path>": <which rule>` |
| a foreign module that is not formed by exactly one file of item 6 | `foreign module <m> is formed by <k> files` |
| a symbol prefix outside FFI-2's form, or two foreign modules with one prefix | `bad symbol prefix "<prefix>" of <m>` |
| a target that is not 1 to 64 bytes of `[a-z0-9_.-]` | `bad target "<target>" of <m>` |
| an archive whose bytes do not hash to its pin | `archive "<path>" of <m> for <target> does not match its pin` |
| a containment tag above 6 | `bad number at byte <offset>` |
| a bundle library outside FFI-2's form | ``<m>: bundle library `<path>` is not `@executable_path/`, at most one `../` and a plain path ending in .dylib`` |
| a bundle library in a row of a target other than `aarch64-apple-darwin` | `<m>: <target> has no bundle libraries` |
| a bundle library with no symbol | `<m>: bundle library <path> lists no symbols` |
| a bundle library's symbol outside FFI-2's form | ``<m>: `<symbol>` of bundle library <path> is not a C symbol name`` |
| bundle libraries, or one's symbols, out of order | `<m>: bundle libraries out of order at <path>` or `<m>: symbols of bundle library <path> out of order at <symbol>` |
| a bundle library, or one of its symbols, repeated | `<m>: bundle library <path> is listed twice` or `<m>: symbol <symbol> of bundle library <path> is listed twice` |
| tag `4` or `6` with no bundle library in any row | `<m>: redundant bundle library rows` |
| tag `4` or `6` in a package whose minimum is below `0.6.0` | `min_hirsel: bundle libraries require Hirsel 0.6.0 or later` |
| a Wasm module whose bytes do not hash to its pin | `module "<path>" of <m> does not match its pin` |
| bytes that end inside an item | `truncated at <offset>` |
| bytes left over at the end | `trailing bytes at <offset>` |
| an encoding over the limits | `over the limit of <limit>` |

A `<name>` is written as in the manifest, a `<version>` as section 1 writes it, a module path `<m>` with `.` between components, and
an offset counts bytes from the start of `C`. So decoding and re-encoding give the same bytes,
two packages with one root have one meaning, and a reader never admits a package that no
manifest could publish. The decoder does not parse an archive's bytes:
[FFI-3](foreign.md#ffi-3-archives-are-admitted-by-their-pin-before-linking) checks them, for the
author when the package is packed and for a consumer when it is linked.

A decoder reads items 1 and 2 first. For an encoding version of 7 or more, a minimum the
running toolchain does not satisfy is the `minimum unsatisfied` refusal of section 9 and
not a decoding failure, whatever follows it in `C`.

**What the compiler reads.** Compile verified published bytes or captured member
bytes. Diagnostics, sites and annexes name the requested member's files by their
package-relative paths. Every other file is `name@major/path`, including those of
coalesced members. Neither the workspace path nor the store path enters the name.

### Reading `C` in a program

The toolchain package `source@1` holds the decoder the compiler uses. It is pure: it needs no
grant and never waits, so it can run inside a Store transaction.

- `source.library.read(root, encoded, rules, limits)` checks `encoded` against its root and
  returns its scoped name, version and bindings. `Bound.tag` is the binding's tag above. For
  tags 1 and 2 the 32 bytes of `encoded` from `Bound.pin` are the exact or tested root, and a
  floor also has `minor` and `patch`.
- `source.library.verify_entries(root, entries, rules, limits)` checks that `entries` are the
  complete closure of `root`: every bound library is there under its name and major, nothing
  else is, and there is no cycle. `verify_bundle` does the same for a package archive.
- `source.library.rules(release, false)` gives the rules of a toolchain at `release`, and
  `source.library.LIMITS` the limits of this document. A program can pass lower limits.

A refusal has a `cause` to match on and the message of the table above. `C` does not say what
authority a package needs. That is what the consumer's own manifest grants (§11).

### Minimum Hirsel

Every package with a scoped or local name declares `min_hirsel` (MIN-1), the least Hirsel
release that can build it. This is a `MAJOR.MINOR.PATCH` in the number ranges above without a
prerelease suffix. It enters `C`. The minimum base is recorded in `docs/spec/package-minimum-base`.

The executing toolchain satisfies a minimum if its numeric version core is at least that
minimum, regardless of prerelease suffix. A local build (`0.0.0`) satisfies every minimum
(MIN-2). Check member manifests and published content before interpreting the rest of the
manifest or content, and before writing a lock or output (MIN-3, MIN-4). An old compiler
reports the required and running versions. A default toolchain suggests `hirsel upgrade`;
a project pin suggests `hirsel toolchain pin --update` and names the manifest. An explicitly
selected compiler reports how it was selected instead.

After binding, every member's minimum must cover every package it reaches through the
effective workspace graph, including selected replacements for tested roots (MIN-5).
A refusal names the member, the dependency and the shortest violating path, breaking ties
by package identity. Raise the member's `min_hirsel` or select a dependency that fits.
`inspect --interface` shows a package's declaration; `audit` shows declarations alongside
dependency rows and the highest dependency minimum reached by each audited member.

A pack or registry publication must use a minimum at least as new as the first reader
of the package encoding (MIN-6). For encodings 7 and 8 that reader is Hirsel 0.6.0. Before
signing, `registry publish` checks the planned package and its captured closure with the
single authenticated tagged compiler whose numeric core equals the declaration, using
that compiler's bundled libraries. No matching signed release or a failed check refuses
publication. A local, nightly or canary compiler cannot supply this proof.

## 2. `hirsel.hdata`

A package, including a workspace root package, may declare
`comptime: Some(Comptime(steps: 50000000, package_steps: 80000000))`.
Omitted fields and an omitted record take the defaults in [MEM-34](budgets.md#mem-34-constant-budgets).
Explicit defaults produce identical content. A workspace, build, test or dependency binding
cannot supply another package’s limits. A changed tuple requires a new root and new image;
only the publisher can repack an old source archive.

The [HDATA specification](hdata.md#project-and-workspace-manifests) defines the
package and workspace roots, their fields, and how the reader checks them.
Every package is a library and can be bound as a dependency. A program also
has an entry. A build whose selected entry registers a Place requires a
package manifest.

An executable build with an ungranted `main` parameter exits with status 2
before writing the output. The diagnostic names each ungranted parameter on
its own line, in declaration order. This applies to builds from the selected
package and to assembly from a stored recipe. Declare the grants in
[`Program.grants`](hdata.md#grants) in `hirsel.hdata`, or use `--dir` and
`--grant` when the package declares no program grants.

Source visibility controls lookup. Canonical content includes internal library sources, so
a body-only edit changes the root even when the public interface stays equal. Only `pub`
declarations appear in the external interface and signature diff. Changing `pub` to `pkg`
removes that export. For borrowing, the interface records the sorted names of a
record's parts, the refinements of each parameter in order and the result anchor's
parameter position and public path. Renaming a parameter or changing the private
fields grouped under an opaque part leaves these facts unchanged. Adding, removing
or renaming a part, changing a refinement or changing a result path changes the
interface ([LANG-8](language.md#lang-8-signatures)).

Authority cards follow calls and function references through internal
helpers and attribute their reached operations to each public export that reaches them.

**The directory convention.** With no manifest, a directory is `local/app@1`,
version `1.0.0`, with `core@1` and `std@1` and entry `main.main`. Each `.hirsel`
file under it forms a module named by its relative path components. This package
can neither join a workspace nor serve as a dependency. In a manifest-backed
project, an unclaimed root `app.hirsel` is a composition unit excluded from
member source identities ([APP-2](app.md#app-2-discovery-and-selection)).

`--inputs FILE` supplies packages, files, logical names and dependency identities
directly. Capture each file once, including those outside the input file's directory.
Both modes read no manifest or lock. Section 8 specifies their lock flag refusals.

### Declared license

`license` holds opaque UTF-8 text. Authors can write `Some("Proprietary")`,
`Some("MIT OR Apache-2.0")` or their own terms. Hirsel preserves the string without
interpreting it. Omission or `None` means unknown. An empty string is distinct from `None`.

The license stays outside C. A license-only edit changes neither P nor any build,
image or cache key. Registry publication carries the declared text unchanged
([registry intents](registry.md#intents)).

## 3. Finding the workspace

A command that takes a package directory D (the current directory by default) finds its
workspace as follows:

1. The **package manifest** M is the nearest `hirsel.hdata` at D or above it. With none, D uses
   the directory convention.
2. If M has a workspace record, the workspace root is M's directory. Otherwise the tool looks
   further up for the nearest manifest with a workspace record. If that manifest lists M's
   directory among its members, it is the root. If it does not, the command is refused,
   because a package inside a workspace that does not list it would resolve differently
   depending on where a command runs. If there is no such manifest, M's directory is a
   single-package workspace. The search ends at a directory the tool may not open. A manifest
   that exists and cannot be read is refused, never skipped. On `hirsel check D`, `hirsel build D`
   and `hirsel test D`, `--workspace-root DIR` ends the search at DIR. A manifest in DIR counts,
   and nothing above DIR is opened. DIR must be D
   or a directory above it. The option chooses only where the search ends, so the output is that
   of the same files with no workspace above DIR.
3. If M has a workspace record without a root package, it is a root and not a package. A command that
   needs one package (build, publish, run, test, inspect, replay, sdk, pack) is refused there.
   `check`, `lock`, `fetch` and `vendor` act on the whole workspace.

The lock is `hirsel.lock` in the workspace root's directory. Directories are compared by the
identity of the directory opened (device and inode), never by the spelling of a path.

`lock`, `fetch`, `add`, `remove`, `update`, `fix`, `pack`, `audit` and `vendor` name manifests and
locks by their path from the workspace root when that root is above the current directory. Their
operands are still relative to the current directory, except `vendor --output` (section 6).

## 4. Workspaces

**App keys.** A top-level `pkg_v1.Package` or `pkg_v1.Workspace` may list
composition files and their nonempty App keys in `apps`. For example,

```text
apps: [("app.hirsel", "notes"), ("ops/staging.hirsel", "staging")],
```

Paths are relative to the manifest. Each normalized file and each key may occur
only once. Paths cannot escape the workspace or use symbolic links. An unlisted
root `app.hirsel` takes the final component of the package name, including for
a workspace with a `root_package`. That key is reserved even if another file
is selected. A workspace without a root package must list every composition.
Every other composition file also needs an entry. Renaming a file together with
its entry or moving the project preserves the key. These entries are App
metadata and do not enter package recipes or published package identities.

A workspace manifest declares its members and may supply dependencies and selections.

**Members.** Each member is a directory relative to the root, under the section 1 path
component rules (a component may also lack the `.hirsel` ending). A member path never climbs
with `..`. Each member directory holds a manifest with a package record. A member whose manifest is a
`Workspace` with a root package is that root package. It inherits from its own workspace record
and not from this root's, its own members do not join this workspace, and its `selections` and
`toolchain` are refused. A `Workspace` without a root package is refused as a member.
A root manifest that also has a package record is itself a member, and `.` is never listed. No
member is listed twice, and no two members share a `name@major`. Members are listed exactly: `workspace.members` has no globs (unlike package `sources` and
`tests.sources`, §1), and a directory is never a member because it sits under the root or
because a member names it by path. Each listed member's directory must find this root by step 2
of section 3: the nearest manifest with a workspace record at or above the member's directory, other
than the member's own, is this root's. A member that a nearer workspace root would claim is
refused before inheritance or lock derivation, so one member directory is never expanded under
two roots.

**Inheritance.** An `Inherit` dependency takes the workspace's declaration under that alias. Workspace
declarations use explicit dependency variants. A path
in it, a `path` or an `archive`, is relative to the root's directory, because the root's
manifest wrote it. A git binding's `dir` is a path inside the commit and is never rebased. An
inherited value is used exactly as written: a member adds nothing to it
and overrides nothing in it. The effective manifest of a member, with every inherited value
expanded, is what the lock and `C` see.

**Edges.** Membership adds no edge. One member uses another only through a `path` binding in
its own `dependencies`, written there or inherited. A binding whose path leaves the workspace
root, or names a directory that is not a member, is refused before any lock is written. A
module that names a package its own package does not bind is refused by name resolution
([LANG-7](language.md#lang-7-names)), whatever the workspace holds.

**Cycles.** Path bindings among members form no cycle. A published library cannot bind a
member, and its bindings are roots, so published content forms no cycle either.

**Selections.** The workspace root's manifest, and only it, may have `selections`: the root
workspace's choice of one exact root for an identity that the closure binds to more than one
root. A single-package workspace's root is its one manifest. Every edge to an identity in
the [selection map](hdata.md#selections) binds the selected root (section 5).
Only `hirsel update` writes `selections`, and `hirsel remove` drops the rows no edge reaches any
more (section 12). A member's manifest with
`selections` is refused. A selection of a member's identity is refused, because a member is
already the workspace's choice for its identity.

## 5. Resolution

Resolution turns the members' effective manifests into the workspace's **closure**: every
`name@major` reached from any member, each bound once. It runs in this order, and the first
refusal stops it:

1. **Manifests.** Read, capture and validate every member's manifest and the root's (sections
   2 to 4).
2. **Member files.** Read and capture every member's `sources`, `tests.sources` and
   `foreign` files once, including archives for other targets, under the reading rule of
   section 1. These bytes are the ones the compiler is handed, the ones a member's root is
   computed from and the ones a build links. A member's archive whose bytes fail its pin is
   refused when its root is computed (section 6) or when a build links it (FFI-3).
   A check that links nothing does not refuse it. Packing or publishing the member also
   refuses a file its header no longer describes (section 6).
3. **Content.** Acquire the `C` of every published root reached, in rounds, until no new root
   appears. The walk is over the **selected graph**: an edge to an identity that
   `selections` names reaches the selected root, and an edge to an identity a member has
   reaches the member, whatever root the edge itself records. A root that only displaced edges
   record is never acquired, and the bindings of its `C` are never walked, so obligations that
   only a displaced root carried are dropped. A **pending** root is one reached and not yet decoded, and pending roots are taken
   in order of the `name@major` their edges expect, and then of root. In each round:
   1. each pending root the running toolchain vendors (a toolchain pin or what it binds,
      below) is opened from the toolchain's vendored copy; each pending root left whose store
      entry is present and undamaged is opened from the store. A root an earlier fetch's
      bundle carried is opened from that bundle. For a root whose declared
      source is a `git` source, the vendored store or the store must also hold that source's
      commit record naming the root (section 7); without it the root stays pending, so an
      edited `rev` is always fetched and never paired with a root its commit does not pack to;
   2. each pending root left that has a declared source, a `url`, `archive`, `registry` or `git` in a
      declaration that binds it, is fetched from its lock source (section 8), the first such
      declaration in identity order of the declaring packages. Only that source is tried, and
      its failure is the refusal. A registry supplies one frame per root. A bundled source puts every entry of its bundle in the store
      (section 7), so it can satisfy other pending roots;
   3. only when the first two steps have nothing left to do, each pending root left is
      fetched from the declared source of its nearest **carrier**: follow the bindings back
      from the root, through published packages whose `C` binds it and then their binders,
      to the first published root that has a declared source, taking the least path in the
      order of section 5's refusal paths. For a bundled source, that bundle holds its whole closure, so it
      holds the pending root, and it is fetched even when that root itself came from the
      store;
      For a registry carrier fetch the selected child's frame directly, using its own scope
      route for a logged floor, or the carrier for an exact pin (registry §5).
   4. a root still pending is refused as `no source`, the least first.

   Each `C` opened is decoded (section 1) once per root, and its bindings join the walk. Then,
   for **every** incoming published edge, a binding of `name@major` to root P by any package,
   the decoded package at the root the edge reaches, P or the selected root, must be
   `name@major`, whether it came from the store, an archive's head or another of its entries,
   and however many edges reached it first; otherwise the edge is refused as
   `fetched identity`. Under `--offline` (and so `--frozen`) only a workspace archive
   may supply a pending root in steps 2 and 3. Refuse the first root still pending (§8).
4. **Binding.** Bind each `name@major` once. Builds never solve: every identity's root is
   fixed by the manifests alone, and this step only checks it.
   - Toolchain packages bind to the toolchain. A toolchain package's published binding is an
     exact edge to the root the toolchain pins. Under an invoker's library root, a toolchain
     package the root holds under `programs/` binds to that source, and a held package that
     cannot stand in for the binding is refused ([library sources](cli.md#library-sources)).
     In a toolchain source workspace, a published pin's `Toolchain(X@1)` edge binds to
     the matching bare-named member supplied by the invoker's library root. The closure
     uses that member's own bindings, and the identity has one binding, the member's.
     Without such a root, an identity the closure binds to the toolchain that a member or a
     published edge also binds is refused, naming what binds it to the toolchain and the
     member or root, with its version, it is otherwise bound to: the installed copy and
     that source would both load. `lock`, `check`, `update`, `remove` and every other
     resolving command apply this one rule, and each takes the library root as
     `--libraries` ([library sources](cli.md#library-sources)).
   - A member binds to the member. Each published edge to its identity must accept the
     member's root (section 6) as an edge accepts a selected root, below.
   - An identity in `selections` binds to the selected root, and every edge to it must
     accept that root.
   - Any other identity binds to the one root its edges record. When its edges record two or
     more different roots, the closure is refused as a **diamond** (section 9). The refusal
     names every root with its least path, says for each edge whether it is exact or a floor,
     and prints the one command that can repair it, `hirsel update <name@major>`,
     when some root satisfies every edge, as below, and otherwise the exact edges that no
     single root satisfies, whose binders must be rebound or republished to agree.

   An edge **accepts** a root Q of its identity when it is an exact edge whose root is Q, or a
   floor edge whose tested root is Q, or a floor edge whose bound version is at most Q's
   version, Q's version has no prerelease, and, when the major is 0, Q's version has the bound
   version's `MINOR`: within major 0 each minor is its own compatibility line. An edge that
   does not accept its bound root is refused (`selection below a floor` or
   `exact edge displaced`, section 9). Equal roots of one identity coalesce: two packages that
   both bind `acme.dev/json@1` to the same root share one package. Different majors are
   different packages and coexist: `acme.dev/json@1` and `acme.dev/json@2` may both be in a
   closure, and so may `a.dev/json@1` and `b.dev/json@1`, whatever their aliases.

   **One root per version.** This check comes first for each identity, before the diamond and
   accept checks. The roots it meets for one identity, every root of an edge to it that step 3
   decoded and the tested root of every floor edge to it, are named by their versions: a
   floor's tested root by its bound version, any other by the version its decoded `C`
   declares. Refuse distinct roots claiming the same identity and version, even if
   every edge accepts the bound root. A displaced exact root is neither decoded nor
   named. A replacement may retain the version if the prior root leaves the closure.
5. **Lock.** Derive the lock (section 8) and compare it with `hirsel.lock`.

**Effective bindings.** Each package of the closure is handed to the compiler with its
**effective bindings**: for each alias in its `C` or its member manifest, the package the
bound identity resolved to in step 4, never the root the binding itself records. A library
whose effective binding differs from the root its `C` records is checked again against the
bound root, its bodies and every key that depends on them included (section 10), so a selected
root that breaks a library's use of it fails that check exactly as a source edit would. The
lock records every such difference (section 8).

**Paths in refusals.** A **top member** is a member that no other member binds. The **path**
to a binding is the shortest chain of bindings from a top member to the package that declares
it, followed by the bound package. Ties are broken by comparing the chains package by package,
each by name bytewise and then by major numerically. A path is written with ` -> ` between
`name@major` identities (`local/app@1 -> local/a@1 -> acme.dev/json@1`).

**Compiler input.** A command on member X supplies exactly the packages reachable
from X. Each package has its own identity, source bytes, implicit `core@1` and
effective alias-to-identity bindings. An alias resolves only in its declaring package.
A package also records whether the toolchain supplied it: an installed toolchain archive, a
member under the invoker's library root `programs/`, or an `--inputs` package marked
`"toolchain": true`. Any other member or published package never is, whatever its name. These
are the invoker's trust, as `core@1` is ([launch](launch.md), the `place` bit).
The member's `tests.sources` join its ordinary sources for testing and inspection of
test declarations. [PROG-4](programs.md#prog-4-tests) defines test execution and pass reuse.
A dependency's tests are compiled as its other declarations are, for ordinary checks, and
are never selected, run or given a per-test configuration. A request never holds two
packages with one `name@major`, so name resolution reads each identity once.

**Toolchain pins.** An in-tree package's manifest (a `core/programs` workspace member, host or
toolchain, or a helper package) may bind a scoped package with an ordinary `Published`
binding, its **pin**. The bound package is an ordinary published package of every closure
that reaches the binder: it has a lock row with its version, root and source, it is never
toolchain-supplied, and its edges take part in the diamond and accept checks of step 4 like
any other. The toolchain vendors the `C` of each pin and of every published package it binds,
in the repository's one vendored store, `core/vendor`, each entry named by its root in the
store layout of section 7, with the commit record of each `git` source the lock of an in-tree
workspace the toolchain checks (`core/programs`, its helper packages, the doc canary and the
`tools/tests/parquet-ranges` test CI runs from the store) names, and nothing else beside them.
The toolchain build reads that store alone and refuses an entry that does not hash to its name,
naming the root, a record naming a root the store does not hold, and a toolchain or helper pin
it does not hold; it embeds the entries and records, so step 3 opens a vendored root without
the store, under `--frozen` too, for a binding that declares no `git` source or the `git`
source a vendored record names: a toolchain is built, and an in-tree package checked, with no
network. A binding whose `rev` was edited without its `root` has no record, so `hirsel lock`
fetches the new commit and refuses unless it packs to the pinned root (GIT-12); `--offline`
refuses it as absent.
The `core/tools/toolchain_pins` program, run as
`hirsel run core/tools/toolchain_pins -- --add PACKAGE SOURCE` (its README names the grants),
binds a pin in that
member's directory under `core/programs` with `hirsel add` (section 12), records it with
`hirsel lock`, and rewrites `core/vendor` from every in-tree pin with `hirsel vendor` and,
after `hirsel fetch --locked` verifies each of those workspaces, the records their locks name; run
without a package and source, it only rewrites the store, and run as
`hirsel run core/tools/toolchain_pins -- --check` it writes nothing
and names each entry the rewrite would change. The toolchain's
`std@1` source inventory maps each package-relative file to a module. Multiple
files can name the same module. `std@1` binds only `core@1`. An ordinary package
manifest claiming the name `std` is refused.

**Toolchain packages and images.** Resolve X's closure before choosing an image.
A core-only member has no `std` on either the source or installed path. An image must
match the requested set exactly, including the toolchain, package identities and
bindings, each published root and each member's image stamp (§10). Ignore an
unsuitable implicit image. For an explicit one, refuse with
`hirsel: --image <path> does not hold exactly this request's packages`.
This rule governs the toolchain image and an explicit `--image`. A published
dependency outside that set uses its own package image, selected by key (§10),
when its dependencies are available as images. If its closure reaches a source
member outside the toolchain image, check the request from source.

## 6. Publishing a library

`hirsel pack [DIR] --output FILE` publishes the selected member. Refuse a local
name from its manifest before reading source files. Resolve the production workspace
and check the member's production sources, including dependency authority (§11).
On a check error, report its diagnostics before encoding, writing output or admitting
any package.
Admit each of the member's own foreign files as a build that reaches every function of its
module would: each archive for its row's target, up to its ABI text (FFI-3), and each
Wasm module (FFI-11). Skip an archive for a target no native program can be built for.
Nothing is linked, so the target's tools and the archives' dependencies aren't needed. The
refusal starts with the file's path.
Compute the member's root as follows.

- A binding to another member is encoded as an exact binding to that member's own root,
  computed the same way, recursively. So a member's root is defined whenever its bindings
  resolve, and it changes when any member it reaches changes.
- A binding to a published library is encoded as an exact binding to the root the identity
  resolved to (section 5), which is the root the check above used.
- A binding supplied by the toolchain is encoded as a toolchain binding.

`pack` refuses a member whose `min_hirsel` is below that of a package in its tested
closure, or below the first Hirsel that reads the encoding it writes (MIN-6).
A native archive row may declare a system library only if the package's minimum
covers the library's first admitting release (`since`), regardless of the host or
selected target. The release belongs to the library, not to individual symbols.
A row may list a bundle library only if that minimum is at least `0.6.0`.

Each binding keeps its alias. Offline `pack` writes exact pins.
Registry publication may encode a tested stable registry or workspace dependency as a floor before
computing the member's root ([registry client](registry.md#5-client-selection-and-transport)). The member's
closure must have no displaced edge: when a selection or a member's root displaces the root
that a published package of the member's closure records, `pack` refuses (`pack, displaced
edge`, section 9), because the archive could not hold both the displaced root its edge pins
and the root that was checked, and section 7 accepts only an archive that is complete under
its own edges.

Use the inventory in §1. Each captured foreign archive must match its pin.
The output contains the member's `C` and all transitively bound non-toolchain
packages, with member bindings encoded by root. Before committing, the complete
output must pass the same decoding and root checks as a fetch. Refuse an output
that aliases a manifest, captured file, lock or store entry by file identity.

Install entries and output in the order in §8. Print one line per archive entry,
head first, as `<name@major> <version> sha256:<root>`.

**Publishing to a registry.** Every non-toolchain child in the checked closure, including
transitive children, needs an authenticated release matching its identity, full version, and
content root at the receiving registry. The child's configured route must match the receiving
origin and trust policy. An earlier workspace job can supply that proof only after its release
is confirmed at the same log. A `file://` Git locator, archive path, or package store can supply
checked bytes but cannot supply release authority. An unused selection is not a dependency.
Local exact pins remain exact; the acquisition locator stays in the producer's manifest or
lock, not in the content or submission. `hirsel pack` writes the archive regardless of its
bindings' sources. Section 5 governs coalescing a member with a published edge, §8 its pin in
the lock, and §10 its root in the check environment.

## 7. Package archives, fetching and the store

**Archive.** Encode the head's library key and the exact tested closure under
[CAC-1 and CAC-2](launch.md#content-addressed-publications). The archive byte limit
bounds both stored bytes and total decompressed bytes. The package count limit applies
to the complete archive. The `.hpkg` extension is conventional.

**Publisher documents.** A library archive may end with one docs entry (CAC-1 kind
12). `hirsel publish` reads the member's optional `hirsel.docs`, a UTF-8 list of
normalized relative paths, one per line (LF or CRLF, up to 64 KiB). Blank lines
are ignored and spaces in a path are significant. The publisher reads only
listed documents under the containment rules of §1. This example of `hirsel.docs`
selects five files.

```text
AGENTS.md
CHANGELOG.md
LICENSE
README.md
docs/setup.md
```

A missing or empty list produces no docs entry. Each listed file must exist,
be regular and contain UTF-8 text. The paths form a separate tree under §1.
The payload is the head root P (32 bytes), the document count (1–64), then
each path and its contents in strictly increasing bytewise path order.
Both path and contents are prefixed with their byte lengths. The count and
lengths use minimal unsigned LEB128. The whole payload is at most 64 KiB.
The **docs digest** is
`H("hirsel.package-docs.v1", payload)` with PROG-10 framing and is the entry's key. Documents
stay outside C, so editing them changes neither P nor any build, image or cache key, and an
embedded archive omits the entry. Every reader checks the limits, digest,
canonical encoding, path tree, UTF-8 and head binding and refuses the archive
on any failure. Readers label the documents as untrusted publisher text, show them
only on explicit request and never load them into prompts or instructions.
Registry publication signs the digest ([registry intents](registry.md#intents)).

**Zstandard profile.** Each entry contains exactly one non-skippable frame encoding
one `C`. Hirsel requires a declared content size within the content byte limit,
a window within the window limit and an absent or zero dictionary ID. Verify the
content checksum if present. Stop decompression at the declared size. Refuse a
length mismatch, trailing bytes or any frame violation as `bad compressed entry`
before decoding `C`. Compression does not enter the root. `pack` uses a fixed
compression level for each frame.
[Zstandard frame format, RFC 8878 §3](https://www.rfc-editor.org/rfc/rfc8878#section-3)

**Sources.** A source is one of:

- a workspace member's path;
- an `archive` path to a package archive on the local file system;
- a `url`, an `https://` URL fetched by one GET, following redirects only to other `https://`
  URLs, with the response body capped at the archive limit;
- a `git` repository and `rev`, a commit fetched over Git's smart HTTP protocol and packed
  by the tool (GIT-1 to GIT-12);
- a `registry` origin, for an exact package frame at `c/<64hex>.zst` under the
  [registry wire and trust rules](registry.md);
- the package store, for a root with no locator, or one a bundle brought in.

**Transport.** A command shares HTTPS connections across URL, Git and registry
requests to the same host. The fetch concurrency limit bounds simultaneous
sources. Concurrent fetches report the first refusal in §5 order. Other verified
bundles may already be in the store. Admission of each bundle follows the rule below.

**Bundles.** An archive or URL supplies its entries. A Git source supplies the
bundle defined by GIT-2. Both follow the same verification rules.

**Verifying a fetch.** Decode every entry under §1 before admitting or using any.
The head must have the bound root and identity. Every published edge must reach an
entry of the expected identity within the bundle itself, even if the store already
holds it. Refuse missing, extra or duplicate entries. A verification failure
admits nothing, including content under the root actually received.

**Partial cache write.** An I/O error during admission may leave a subset of
verified entries, each whole. Report the partial write and its cause. Leave the
manifest and lock untouched.

**Store.** `--package-store DIR` takes precedence over the environment. Otherwise,
the store is `hirsel/packages` under an absolute `$XDG_CACHE_HOME`, or
`$HOME/.cache/hirsel/packages` if only `$HOME` supplies an absolute path.
If neither supplies one, resolution refuses and asks for `--package-store DIR`
or an absolute cache base. `TMPDIR` has no role in selecting the store.
The only entry name for P is `xx/<62 hex>`, splitting its lower-case hex after
the first two digits. Its bytes are the decompressed `C`. A reader sees a whole
entry or none. Installing an undamaged entry already present writes nothing.
On each open, verify the hash against the name and decode under §1. Treat a hash
or decoding failure as damage. A fetch may replace it. An offline request reports
damage separately from absence.

**Commit records.** The store answers a root that a `git` source declares only for
that source. When a Git bundle passes verification and is admitted, write
`git/<64 hex>`, named by the SHA-256 of the source spelling `git:<git>#<rev>[/<dir>]`
and holding the head root's 32 bytes. A root whose declared `git` source has no
record naming it is absent, whatever entries the store holds, so it is fetched from
that source and refused there if the commit packs to another root. A root with any
other declared source, or none, needs no record.

**Vendoring a locked workspace.** `hirsel vendor [DIR] (--output STORE | --archive FILE) [--package-store CACHE]`
uses frozen resolution for the whole workspace. Every effective published root must be one the
running toolchain vendors (section 5) or be present and undamaged in the input package store, and
the derived lock must match `hirsel.lock`. The exported set is complete either way: a root the
toolchain vendors is copied like any other.
The command requires no locator to be available, even when the store holds the last copy of a
pin. It copies the verified `C` of each effective published root under its ordinary store name,
and the commit record of each `git` source the lock names.
Member and toolchain rows, displaced tested roots and unrelated cache entries contribute no files.

`STORE` is relative to the workspace root. Its parent must exist inside the workspace.
The command installs the complete store at an absent or empty directory and refuses a
nonempty destination. It preserves the manifests, including locators, selections, aliases and
authority ceilings, the lock, and the tested roots recorded in published content.
Commit the store with the workspace. With the same toolchain, a fresh checkout can run
`hirsel check DIR --frozen --package-store STORE` from the workspace root with an empty user
cache. This reproduces the locked build offline. Current registry status requires the fresh
verified replay specified in [registry §5](registry.md#5-client-selection-and-transport).

**The closure archive.** `--archive FILE` takes the place of `--output STORE`; exactly one is
given. `FILE` may be relative or absolute, and must lie where the command can write, as `STORE`
does for `vendor import` below. The same frozen resolution writes one [CAC-1](launch.md#content-addressed-publications) bundle to `FILE`,
atomically: the root is the package lock (kind 11, the SHA-256 of the exact `hirsel.lock`
bytes), and the entries are one library frame for each effective published root, followed by
the lock. It holds no registry history, no user cache entry and no other store content. The
aggregate bounds of this section apply. On success the command prints a v2 envelope with the
same `result` fields as `vendor info --json` for the lock it exported.

`hirsel vendor info [DIR] --json` prints one v2 envelope and exits 0. Its `result` has these fields:

| Field | Value |
|---|---|
| `schema` | 1, the version of this archive layout and key |
| `key` | 64 lowercase hex digits, or null when `skip` is set |
| `skip` | null, `"no-lock"` (the workspace has no `hirsel.lock`) or `"no-workspace"` (`DIR` has no manifest) |
| `release_record_sha256` | the release record digest the launcher selected, or null for a compiler run from a path |
| `workspace` | SHA-256 of the member ids `name@major` in ascending order, joined by line feeds; null with no workspace |
| `lock_sha256` | SHA-256 of the exact `hirsel.lock` bytes; null with no lock |

`key` is the SHA-256 of the JSON object
`{"schema":1,"release_record_sha256":R,"workspace":W,"lock_sha256":L}` with those four values,
in that order, with no whitespace. A job with a `skip` neither saves nor restores.

`hirsel vendor import [DIR] --archive FILE --package-store STORE` restores an archive into a
store for one job. It reads the whole archive first, under the same bounds: every library frame
inflates, hashes to its key and decodes under §1; the lock entry hashes to the root; the
entries are exactly the published roots the archive's lock pins, each holding the pinned
package; and that lock is byte-equal to the workspace's `hirsel.lock`. Only then does it build
the store beside `STORE`, with the commit record of each `git` source the lock names, and
rename it into place. `STORE` must be absent or an empty
directory; import never merges into or replaces a store that holds anything. Any refusal
leaves `STORE` as it was.
`FILE` may be any readable path. `STORE` may be relative or absolute, and may begin with `../`. It
must lie under the working directory or the user cache root, the two places the command can write,
and its spelling must pass through one of them.

| Exit | Meaning |
|---|---|
| 0 | The store is installed. |
| 66 | `FILE` does not exist. |
| 65 | The archive failed framing, a bound, a digest, a decode, its inventory or the lock comparison. |
| 2 | An argument or filesystem operation failed, including a nonempty `STORE` and a workspace with no lock. |

### Preparing an archive for guest compilation

**The host fixes the closure.** The archive is the whole set of packages a guest
can import. The host chooses it: a file from `hirsel prepare-closure`. Guest
source declares no dependency, adds no package and reaches no registry or package
store. An import outside the closure is an ordinary unresolved-import diagnostic.

**Shared types come from one pinned package.** A type that the host program and
the guest both name is declared in one package that the host depends on and that
the closure pins. The guest archive is prepared from the same lock entry as the
host's dependency, so both sides hold the same package content and the same
nominal identities ([PROG-9](programs.md#prog-9-code-descriptors)). The host names
those types in the signature it pins ([PACK-3](packing.md#guest-source)), and a
guest export either has that signature or is refused. A guest that declares a type
of the same shape in its own source has a different type.

`hirsel prepare-closure ARCHIVE --output FILE --max-bytes N --max-packages N` verifies
the package archive under §7 and atomically publishes those exact bytes to `FILE`.
The command reads a local regular file. It uses no package store, workspace lock
or registry. `--max-bytes` bounds both the archive file and the sum of its expanded
contents. `--max-packages` counts the head and all dependency packages, so a shared
dependency counts once. Both limits are required and fit within the archive limits
in §7.

The archive reader names a missing or extra root, a digest mismatch or a malformed
entry. A stored size, expanded size or package count over its bound reports that
bound. A verification refusal publishes no file and leaves an existing output
intact.

On success the command exits 0 without printing a receipt. It verifies every
packaged root and writes an exact copy of the input archive. Use `cmp ARCHIVE FILE`
to confirm the two files match. A transport SHA-256 identifies the archive bytes;
a package root identifies canonical package content. `hirsel inspect ARCHIVE --interface`
prints public declarations rather than the roots. Give the prepared file's bytes
to `compiler.closure` as described in [PACK-3](packing.md#guest-source). To export
and import packages pinned by a workspace lock instead, use the separate
[`hirsel vendor` flow](cli.md#vendoring-a-workspace).

### Git sources

The commit locates the content. The library root authenticates it (GIT-12).

**GIT-1. The binding.** The [HDATA Git locator](hdata.md#dependency-bindings)
identifies a repository, a commit and its package directory.

1. `url` is an `https://` URL with a lower-case host, an optional port and a path, and no
   user information, query or fragment. It is kept exactly as written, and nothing is
   appended to it or removed (no `.git`, no trailing `/`). A host in another case is refused,
   so one repository is not two sources by its spelling. `url` may instead be `file://`
   followed by an absolute path with no empty, `.` or `..` component and no `?` or `#`: a
   **local repository**, a repository on this machine. The tool reads its objects from the
   git directory found at that path (a `.git` directory, a `.git` file naming a linked work
   tree's git directory, or a bare repository), honouring `commondir` and
   `objects/info/alternates`, from loose objects and version 2 pack indexes. Every object
   read is checked against its id by GIT-9's hashing, and the work tree's files are never
   read. A failed local blob read reports the object id, the local reader's 128 MiB limit
   and the reader's diagnostic. A local repository has no `reference`; its binding names
   the commit alone.
2. `rev` is the commit's full object id in lower-case hex: 40 digits names a SHA-1
   repository and 64 a SHA-256 one. It is never shortened.
3. `dir` is the package's directory in the commit's tree, under the path component rules of
   section 1 with `/` between components and without the `.hirsel` ending. Absent, the
   package is at the top of the tree. It is never written as `.` or with `..`.
4. `reference` is a full reference name, `refs/heads/<branch>` or `refs/tags/<tag>`, the one
   `hirsel add` resolved to `rev` (GIT-10). Resolution, the lock and every key ignore it; only
   `hirsel add` and `hirsel update` read it (GIT-11).

The binding's **source spelling**, used by the lock and in diagnostics, is
`git:<git>#<rev>` followed by `/<dir>` when present. A **snapshot path** in a
diagnostic uses `git:<git>#<rev>/<path>`, with the path relative to the commit tree.

**GIT-2. What a commit yields.** For a git source the tool, in this order:

1. fetches `rev` (GIT-7, GIT-8) and checks its pack (GIT-9), or, for a local repository,
   reads `rev` and the objects it reaches from the repository, refused as `git protocol`
   with cause `<path> has no commit <rev>` when it is not there;
2. reads the commit tree as a snapshot under GIT-3 without writing it to disk;
3. finds the package: its manifest is `<dir>/hirsel.hdata` in the snapshot, and its workspace
   is found by section 3 with the snapshot's top as the highest directory searched. So a
   workspace record above `dir` that does not list `dir` refuses, as it would in a checkout, and
   nothing above the top of the tree is ever consulted. A `dir` without a manifest, or whose
   manifest has a workspace record without a root package, is refused. The package record must be
   the binding's `name@major` (the `member identity` refusal of section 9, with the source
   spelling in place of the path);
4. reads the **reached set**: the workspace root's manifest, the package, and every member
   its `path` bindings reach, transitively, each under sections 2 to 4 with snapshot paths in
   place of host paths. Members that the package does not reach are not read beyond the
   root's `members` list, so an unrelated broken member upstream does not stop the
   dependency. The reached members must each find this root (section 4); a `path` that does
   not name a listed member, or that would leave the top of the tree, is refused as
   `path not a member`. The snapshot's `hirsel.lock` is never read, and no `tests`,
   `program` or `[tool]` entry of the snapshot is read beyond the manifest's validation;
5. packs: computes the package's root and each reached member's root by section 6, with each
   member binding encoded as an exact binding to that member's root and each published binding
   by its root, a reached member with a local name refusing as `pack, local` does, and
   acquires the `C` of every published root those packages reach (GIT-6). The package's `C`
   is the bundle's head;
6. verifies the bundle under §7 before admitting any entry. The encoded archive
   must fit the archive byte limit or refuse as `over the limit of <archive byte limit>`.

A successful `pack` of the same package in a byte-preserving checkout gives the
same head and verified entries, byte for byte, and the same roots. A Git source reads only reached members (step 4), so an unrelated
broken member may prevent checkout-wide resolution without affecting that source.

**GIT-3. Reading the snapshot.** Paths are looked up one component at a time in tree
objects, by exact bytes, never through a file system:

1. A tree entry's mode is an octal number, written in the tree object without leading
   zeros: `100644` or `100755` (a regular file; the executable bit is ignored, as permissions
   are in section 1), `40000` (a directory), `120000` (a symbolic link) or `160000` (a
   submodule commit). Also accept Git's directory spelling `040000` and regular
   file spelling `100664`. File modes do not enter a library root. A tree that holds any other mode, or two
   entries of one name, is refused when it is read. A tree that is never read is never
   checked.
2. Follow a link's blob as a relative UTF-8 target under §1. Refuse an absolute,
   empty, non-UTF-8 or oversized target as `resolves outside the package` (or
   workspace for a member directory). Apply the snapshot link target limit.
   The boundary is the package for its manifest, sources and foreign artifacts,
   the workspace root for member directories and declared archives, and the top
   of the tree for `dir` and workspace discovery.
3. Exceeding the link traversal limit refuses as `does not resolve to a regular file`.
4. The final object of a file path is a regular file's blob, and the listed path names its
   bytes. A path that ends at a directory, at nothing or at a submodule is refused.
5. A walk that meets a `160000` entry is refused as reaching a submodule (GIT-5).
6. A directory's identity in the snapshot is the sequence of entry names of the walk taken to
   it, after links are followed. It is never a tree object id, because two equal directories
   share one tree id. Section 3's comparison of directories "by the identity of the directory
   opened" uses this identity for a snapshot.

Listed paths already obey section 1's path rules, so a non-UTF-8 name or a case collision can
appear only among entries no manifest lists, and those are never read. The tree rule of
section 1 applies to every packed package as it does to a member.

**GIT-4. Nothing in the repository runs or changes bytes.** The tool never runs `git` or any
other program to fetch or read a commit, and never writes a snapshot file to disk. It reads
only the manifests, listed sources and listed archives of the reached set and the
`archive` declarations of GIT-6. The bytes of a file are its blob's bytes exactly.
`.gitattributes` and its `text`, `eol`, `ident`, `filter`, `export-ignore` and `export-subst`
attributes, `.gitmodules`, `.lfsconfig`, every other dot file, hooks, and the host's Git
configuration and environment have no effect on what is fetched or packed. So the root is
the same on every host and with every installed Git, and no attribute, filter, hook or
helper is ever a way to run code.

**GIT-5. Submodules and large-file pointers.** Submodules are never fetched. A `160000`
entry that no read path meets is ignored; one that a read path meets refuses the path
(`reaches submodule`). A Git LFS pointer is a small text blob and is packed as its bytes, as
every blob is: a listed source that is a pointer fails to check, and a listed archive that is
a pointer fails its pin. The pin refusal says when the found bytes are an LFS pointer (they
begin with `version https://git-lfs.github.com/spec/v1` and a line feed), so the cause is
plain; the hint changes no outcome. A package that needs binary archives commits them as
ordinary blobs or publishes an archive.

**GIT-6. Bindings inside the snapshot.** A reached package's bindings are read from its
effective manifest in the snapshot, the snapshot root's dependency map
inherited as section 4 says:

1. a toolchain binding is a toolchain binding;
2. a `path` binding names a reached member, packed by GIT-2 step 5;
3. a published binding `{ major, root, … }` is acquired as the whole of resolution step 3
   acquires one, carriers included, with the snapshot's declarations as the declarations:
   from the store when it holds the root undamaged (and, for a declared `git` source, its
   commit record), then from the source the snapshot
   declares for it, then from the declared source of its nearest carrier in the snapshot, so a
   store entry whose own child was lost is refilled from its binder's source. A declared
   source is an `archive` resolved lexically against the snapshot's workspace root and read
   from the snapshot by GIT-3, a `url` fetched by one GET, or a `git` source fetched by GIT-2
   at its `rev`, never by a ref. With none of these it is refused as `no source`. A
   snapshot read from a remote repository may not declare a `file://` source: the commit
   would name a repository on its consumer's machine, so it is refused as
   `<binder>: <spelling> binds <source>, a repository on this machine`. A snapshot's
   locator cannot request an operator credential. To allow a nested Git fetch to
   use one, explicitly pin its package, root and repository snapshot in the
   consuming workspace's dependencies or selections.

A nested fetch is verified against the root that binds it. Its pack is held in the temporary file
of GIT-9 and the rest in memory. Nothing a git
source acquires is written to the store until the outermost bundle passes section 7; a
refusal anywhere, the outer root included, keeps nothing. The package count limit
applies to the entire bundle. The nested fetch count and received byte limits
include the outer fetch and every fetch it causes. Refuse the first excess fetch
as `fetch count` or the first excess byte as `over the limit of <received byte limit> received`. Fetch a given (`git`, `rev`) only once per command,
including when used for multiple directories. Under `--offline` use §8.

A git dependency chooses hosts its consumers contact: the `url` and `git` declarations in its
snapshot are fetched on a cold store, during `add`, `fetch`, `--locked` and plain builds,
though the lock records them only as `via:<id>`. An archive cannot do this, because it is
complete on its own. The set is fixed by `rev`, which the pack check binds, so only the
commit's author chooses it, never a server; `hirsel add` and `hirsel fetch` print every
source they contact, nested ones included, under `fetched`.

**GIT-7. Transport.** Use [Git protocol v2](https://git-scm.com/docs/protocol-v2)
over smart HTTPS with the trust roots and proxy settings used for archive URLs.

1. `GET <git>/info/refs?service=git-upload-pack` with `Git-Protocol: version=2`.
   Without a credential, follow HTTPS redirects up to the discovery redirect limit.
   Each target must be an info/refs request: its path ends in `/info/refs`, its query is exactly
   `service=git-upload-pack`, and it has no user information; any other target refuses as
   `redirected to <url>, which is not a Git endpoint`. The URL it ends at, less the
   `/info/refs` suffix and query, is the base for every later request of the command, and it
   is never written to a manifest or a lock. The response must be a version 2 capability
   advertisement that offers `fetch`; anything else refuses as `the server does not speak Git
   protocol version 2`. Its `object-format` (absent means `sha1`) must match the length of
   `rev`.
2. A fetch is one `POST <base>/git-upload-pack`, `Content-Type:
   application/x-git-upload-pack-request`, `Git-Protocol: version=2`, that never follows a
   redirect. Its request is `command=fetch`, `object-format`, then `ofs-delta`,
   `no-progress`, `deepen 1` when the advertisement offers `shallow`, exactly one
   `want <rev>`, and `done`. It never sends `have`, `thin-pack`, `filter`, `include-tag`,
   `packfile-uris` or `sideband-all`. So the pack holds every blob of the commit, not only
   the package's: one request and one pack, with no state between requests. A repository
   whose commit is over the response limit cannot be a git source, and the limit's refusal
   says so (section 9).
3. The response is read section by section. Exactly `acknowledgments` and `shallow-info` are
   read and not used; any other section, `packfile-uris` and `wanted-refs` included, refuses
   as `the server sent an unexpected <name> section`. The `packfile` section is read as Git's
   side band: band 1 is pack bytes, band 2 is progress and is discarded, and band 3, like an
   `ERR` packet anywhere, refuses. For anonymous requests the refusal includes the server's
   text; `not our ref` instead refuses as `the server would not send commit <rev>` (GIT-8).
   Band 1 bytes after the pack's
   trailing checksum refuse as `trailing bytes at <offset>`.
4. Only a repository named in a local workspace binding or selection, or explicitly
   passed to `hirsel add`, may use an [operator credential](hdata.md#private-git-credentials).
   Read the credential file only when starting an online acquisition for an exact route;
   neither a cache hit nor `--offline` opens it. Use verified HTTPS and attach the
   credential only to that repository's discovery and `git-upload-pack` requests. Refuse
   all redirects on those requests and do not retry anonymously. An anonymous redirect
   never selects a credential. The tool reads no `.netrc`, cookies or credential helper.
   An anonymous 401 or 403 can mean the repository does not exist or requires authentication.
   Authenticated errors identify the binding without printing credentials, response text,
   protocol error text or redirect locations. Authorization does not enter the lock or
   content identity.

**Limits.** Count bytes as received. Refuse any `Content-Encoding`. Apply the
advertisement limit to discovery, the reference listing limit to `ls-refs`, and
the archive byte limit to a fetch response. The read idle timeout applies to
both Git and URL responses. Refuse a pack header above the object count limit
before reading objects. An object's inflated length must equal its header.
For deltas, count the result size and check it before constructing the result.
Each result fits the archive byte limit and their sum fits the inflated pack
limit. Bound delta chains by the delta depth limit. Refuse immediately at the
first exceeded pack limit as `bad pack`, before consuming the remaining response
or admitting anything. Packed content also obeys §1.

**GIT-8. A build asks for the commit, never a ref.** Every fetch outside `hirsel add` sends
`want <rev>` and lists no references. A server need not retain or serve that
commit. Translate `not our ref` to `the server would not send commit <rev>`.
A different source of the same content preserves its root. A server may share Git
objects across forks, so serving a commit provides no proof of repository ancestry.

**GIT-9. Checking the pack.** The tool stores the pack in one temporary file while it arrives,
in the user's cache directory, or in the working directory of a user who has none. The file has
no name once it is open, so nothing else can read a pack that is not yet checked, and it is gone
when the command ends for any reason. Before reading the snapshot, the tool checks:

1. the pack's header, version 2 or 3, and its trailing checksum;
2. every object ID against the Git hash of its type, size and bytes.
   SHA-1 requires collision detection. Refuse a flagged object even if the
   package never reads it;
3. that every `REF_DELTA` base is in the pack (a thin pack is refused), and every
   `OFS_DELTA` base is the start of an earlier entry of the pack;
4. that the object `rev` is in the pack and is a commit, that its tree and every tree and blob
   the walk reads are in the pack with the type the walk expects, and that each commit and
   tree read is well formed: a commit begins with a `tree` line naming an object id, and a
   tree is a sequence of entries, each a mode, a space, a non-empty name without `/` or NUL,
   a NUL and an object id.

**GIT-10. Resolving a reference.** `hirsel add` and `hirsel update` resolve a reference, with one `ls-refs`
request (`symrefs`, `peel`, and a `ref-prefix` for each candidate name) on the base of GIT-7:

1. a `REF` of 40 or 64 lower-case hex digits is the commit itself: nothing is listed and no
   `ref` is written;
2. `refs/heads/<b>` or `refs/tags/<t>` names that reference exactly;
3. any other `REF` is looked up as `refs/tags/REF` and `refs/heads/REF`; when both exist it is
   refused as ambiguous, so no spelling means two things;
4. no `REF` names the branch `HEAD` points at, which must be a `refs/heads/` reference, and
   `hirsel add` prints `HEAD of <git> is <ref> at <rev>` so the choice is seen.

Every match is on the whole name: `ref-prefix` only filters the listing, and a listed
`refs/tags/v10` never answers `v1`.

An annotated tag is peeled to the object it names, and the resolved object must be a commit
(checked on the fetched pack). The `ref` written is the full name.

**GIT-11. Mutable references.** The source key is (`git`, `dir`). Builds use
the pinned commit. An update of a bound reference resolves it again. For a
change, print both commits and roots. A tag `moved` and a branch `now names another
commit`. The shallow fetch cannot establish the direction of a branch change.
The row keeps its reference. A commit-only row has no reference to follow: an update reads
it again at its `rev` and binds that commit's root. When that leaves the row as it was, `hirsel update`
says that the commit does not move and prints the `hirsel add` that changes the row. It asks the
server nothing for this, so it does not say whether a branch has moved.

Adding the same source and reference refuses movement before admission and names
`hirsel update <alias>`. Adding a different reference or explicit commit for that
source replaces the binding and prints both commits and roots. The same commit,
root and reference give `unchanged`; another reference to the same commit is written. Section 5 governs version uniqueness after rebinding.

**GIT-12. Offline and locked.** Apply §8 to Git as to other sources. A binding's
root is a function of its locator: a warm store, an empty one and a toolchain that vendors
the root give the same root or the same refusal. A store or vendored entry answers a Git
binding only with the commit record of its `git`, `rev` and `dir` (section 7), so no lock is
written that pairs a `rev` with a root its commit does not pack to. After an edit of `rev` or
`dir` that leaves `root` as it was, every command fetches the new commit and
refuses as `fetch mismatch` unless it packs to the pinned root, `--offline`
refuses as `offline, absent`, and `hirsel update <alias>` binds the new commit's
root. Beyond commit records the store retains verified `C` only. Another command needing the commit for a different `dir`
must fetch it again if its required content is missing.

**Optional discovery index.** No command consults a discovery index or uses it
as an authority. A website may accept a URL without account ownership and list
multiple URLs for one identity. Its append-only rows hold `{id, root, url, first_seen}`.
The timestamp is the first verified fetch of that URL and root. Derive other
fields from verified archives. Mark a change at a URL with a new row. Display
`hirsel add <url> --root sha256:<root>`. A root and URL from one compromised
page provide no independent publisher authentication.

### Package settings

| Setting | Default | Applies to |
|---|---:|---|
| Content byte limit | 64 MiB | Encoded `C` and frame content size |
| Asset count | 64 | Paths per package |
| Asset bytes | 1,048,576 | Sum of raw lengths per package |
| Document count | 64 | Paths in the head's docs entry |
| Document bytes | 65,536 | Entire docs payload, including the head, paths and framing |
| File, asset and foreign archive row limit | 65,536 | Combined count per package |
| Archive byte limit | 512 MiB | Stored archive, aggregate expanded archive, URL or Git fetch response, individual Git object result |
| Package count limit | 4,096 | Entries in a complete bundle |
| Window limit | 8 MiB | Zstandard frame window |
| Fetch concurrency limit | 8 sources | Simultaneous source fetches per command |
| Link traversal limit | 40 links | Member and snapshot path walks |
| Snapshot link target limit | 4,096 bytes | Target blob |
| Discovery redirect limit | 3 redirects | Git capability discovery |
| Nested fetch count limit | 256 fetches | One Git source and all its nested fetches |
| Received byte limit | 1 GiB | Responses for the outer and nested fetches together |
| Advertisement limit | 64 KiB | Git capabilities response |
| Reference listing limit | 16 MiB | Git `ls-refs` response |
| Read idle timeout | 60 s | Git and URL response with no new byte |
| Object count limit | 4,194,304 | Git pack header |
| Inflated pack limit | 4 GiB | Sum of all Git object result sizes |
| Delta depth limit | 4,095 links | Git pack delta chain |
| Diagnostic text limit | 256 bytes | Server text and tree fields printed in a diagnostic |

Package name, version, alias and path widths in §1 define the canonical language of `C`.
The link traversal default follows [Linux path resolution](https://man7.org/linux/man-pages/man7/path_resolution.7.html).
The delta depth default follows [Git pack depth](https://git-scm.com/docs/git-pack-objects#Documentation/git-pack-objects.txt---depthltngt).

## 8. `hirsel.lock`

The lock is the workspace's resolved closure, written down so that a change in it can be
reviewed and so that a locked command can say what changed. It is derived entirely from the
effective manifests and the bindings in the published `C`s. No command ever reads a binding
from it, so it is never a second source of truth.

**Test lock.** If any workspace member declares a test dependency, commands that
include test sources (`check`, `test`, `audit`, and inspection of tests) resolve the workspace
with those edges and use `hirsel.test.lock`. The schema, canonical row ordering and
lock flags are the same as for `hirsel.lock`; only the file name in the first-line
comment changes. Production commands resolve without those edges and continue to use
`hirsel.lock`. Workspaces without test-only bindings use `hirsel.lock` for both.
The checks run by `pack` and `publish` use only production sources and bindings.
A test-only alias cannot be used by a production file, even in a module shared with
`tests.sources`. Test-only bindings and sources never enter a published library's `C`.

**Rows.** The lock is a typed `.hdata` document with root `pkg_v1.Lock` (`packages: Map[String, LockRow]`). It has one entry per `name@major` of the closure, sorted by name bytewise and then by major numerically. `core@1` has no entry and appears in no edge list. Each `LockRow` has:

- `kind: LockRowKind`, an exhaustive sum eliminating cross-kind optional fields:
  - `Toolchain`, for an installed toolchain package (no version, root, source, or `tested`);
  - `Member(version, dir, exact_root, sources, test_sources)`, for a workspace member: `version` from its manifest (section 1), `dir` relative to the workspace root (or `.` for the root), `exact_root: Some("sha256:...")` only when the member coalesced with an exact published binding (section 6), `sources: Some([LockedSource(path, module, sha256), ...])` iff the member's `sources` uses glob or exclusion patterns, and `test_sources: Some([LockedSource(path, module, sha256), ...])` iff `tests.sources` uses glob or exclusion patterns. Each `LockedSource` list is sorted bytewise by `path`, pins every resolved source's exact path, derived or explicit module, and `"sha256:<64 hex>"` content digest, and is omitted when the member lists only literal paths. The compiler verifies every pinned `LockedSource` path, module, and SHA-256 digest against the captured source bytes before compiling, and `--locked` / `--frozen` refuse any added, removed, renamed, or modified source file;
  - `Published(version, root, source, tested)`, for a published library: `version` from its decoded `C`, `root` the identity resolved to (section 5), `source: LockSource`, and `tested: Some([TestedOverride(edge, root), ...])` only when its `C` records, for some edge, a root other than the one the edge's identity resolved to (sorted as the rows are, never `Some([])`).
- `source: LockSource` on `Published` rows is one of:
  - `Archive(path)`, relative to the root;
  - `Url(url)`;
  - `Registry(origin)`, for an explicitly routed registry declaration;
  - `Git(url, rev, dir)`, with `dir` omitted when absent (a Git reference name never enters the lock);
  - `Store`;
  - `Via(id)`.
- `edges`, the row's bindings as `name@major` texts, sorted as the rows are. An alias never appears: two aliases of one identity are one edge.

Source selection depends only on declarations and published bindings. Choose the
first declared URL, archive, registry or Git source binding that root: the root package's, then
each member's in the workspace's `members` order. Members may name different sources for one root.
A check accepts the lock's row for all of them, and reads and verifies every archive that the
checked closure names. A root alone declares no source. Otherwise use `Via(id)`
for the first binder in identity order, a published package or a toolchain package that pins
the root (section 5), or `Store` if there is none.
A Git reference name never enters the lock. Member rows use `Member(version, dir, exact_root)`.
Keep an exact coalesced pin visible as `exact_root: Some(...)`. An ordinary member row omits `exact_root`.
Use normalized `/` paths without trailing slash, `.` or `..` components, except
`.` for the root member. Deriving the [lexical archive path](hdata.md#dependency-bindings) performs no I/O.

**Bytes.** The lock has exactly one canonical `.hdata` encoding, so comparing locks is comparing bytes:

```hdata
// hirsel.lock: written by hirsel; do not edit.
pkg_v1.Lock(
    packages: [
        ("fixture.test/json@1", LockRow(
            kind: Published(
                version: "1.0.0",
                root: "sha256:7e901515569017a3661a4c9c126e7b544b15171f4ec63beb162a1f2c3d82be62",
                source: Archive("vendor/jx.hpkg"),
            ),
            edges: [],
        )),
        ("local/app@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: ".",
            ),
            edges: ["fixture.test/json@1", "std@1"],
        )),
        ("std@1", LockRow(
            kind: Toolchain,
            edges: [],
        )),
    ],
)
```

An empty lock writes `// hirsel.lock: written by hirsel; do not edit.\npkg_v1.Lock(packages: [])\n`.
Every string uses the `.hdata` canonical escapes (`\"`, `\\`, and `\u{...}` for control and
bidirectional-formatting code points). Absent optional fields (`exact_root`, `sources`, `test_sources`, `tested`, `Git.dir`)
are omitted rather than written as `None`, and lines end with a line feed alone.

**Inert inventory.** `hirsel.ai/source` (`lock_inventory.inventory`) reads
supplied bytes within the caller's data limits. It checks row validity, canonical
identities, unique directories and roots, edges, binders, tested overrides and
acyclic reachability from members. It returns the workspace directory once,
with absent identity when it has no package, and every other local member.
Published pins follow paths from any member that never cross a `Toolchain`
row. Another path through the toolchain does not exclude a shared pin. All
locators are inert. Inventory alone proves neither freshness nor content.

For external tooling, `hirsel lock inspect --stdin [--json]` performs the same
inert inspection on supplied `hirsel.lock` bytes read from standard input with
zero filesystem, workspace, or network I/O, and reports both the member /
compiler-query inventory (stopping at `Toolchain` rows) and the complete frozen
publication closure (including `Toolchain` rows and toolchain-only pins).

**Staleness.** Compare the bytes against the derived lock. Commands refuse a TOML
`hirsel.lock`. Delete that file and run `hirsel lock` to write the current format.
On a difference between current-format locks, report changed rows in lock order. Prefix each line
with two spaces and `<id>: `, then `added`, `removed` or `<field> <old> -> <new>`. Within a row
report `version`, `root`, `source`, `edges`, `tested`, `sources`, then `test_sources`. Render an absent version or root as
`none`. If the file cannot be parsed as a valid `pkg_v1.Lock` document or parses to equal rows
with different bytes, print only `  hirsel.lock is not in the form this hirsel writes`.

**Who writes it.** Concurrent workspace edits serialize: if two adds succeed,
both bindings survive. A refused add cannot discard the other edit. Every
command that resolves a workspace (check, build, publish, run, test,
inspect, replay, sdk, pack, fetch, vendor, lock and audit) derives the lock; `add` and `update` derive it from the manifests they commit (section 12). `vendor` always compares in frozen mode. In the default update mode, a command
whose derived lock differs from the file writes the derived lock, through a temporary file and
a rename, at its **commit point**. For every command but `pack` that is when resolution has
succeeded, before the command's own work: a later compile error or failing test leaves the
written lock, which describes the resolved workspace correctly. `pack` first builds and
verifies its whole archive, its limits included, and then writes the lock, puts the entries in
the store and installs its output, in that order. A refusal before the commit point writes no
lock. Each write is atomic on its own, and a later I/O failure can leave earlier writes, which
are correct by content; nothing is rolled back. It writes `hirsel: created hirsel.lock` to stderr when there was none, or
`hirsel: updated hirsel.lock:` followed by the change lines, and then goes on. `hirsel lock`
does only this, and `hirsel new` writes the first lock with the package.

**Input modes.** Only a command given a package directory inside a workspace has a lock. With
`--locked` or `--frozen`, a directory without a manifest, `--inputs`, a `--recipe` build and an
SDK request for an executable are refused with `hirsel: --locked needs a workspace lock; <what
was given> has none` (or `--frozen`), and never fall back to the directory convention.
`hirsel tape replay PACKAGE` and `hirsel sdk` given a package directory resolve through this chapter
like `check`, honour the flags and the package store, and `sdk` passes them on to the build it
runs.

Three flags set a request's mode, with Cargo's meaning. They combine freely, in any order:

| Flags | Network | Lock |
|---|---|---|
| none | allowed | written when the derived lock differs |
| `--locked` | allowed | must exist and be current; never written |
| `--offline` | none | written when the derived lock differs |
| `--frozen` | none for packages | must exist and be current; never written |
| `--locked --offline` | none | must exist and be current; never written |

A `build` without `--remote` uses no network under any of them, and writes or checks the lock as
the flags it was given say.

**`--locked`.** Any of those commands refuses a missing or stale lock and writes nothing. It
may still fetch pinned content that the store lacks, because a fetch only fills the store with
verified bytes the manifests already pin.
An upgraded toolchain can change bundled dependency roots and edges. Review the reported changes,
then run `hirsel lock .` from the workspace root with the upgraded toolchain before retrying the
locked command.

**`--offline`.** Setting `HIRSEL_OFFLINE=1` has the same effect on package resolution.
Use the toolchain and verified store entries first. When the store
lacks an archive head or any entry it binds, read the declared `Archive` relative to its
manifest, confined to the workspace. Verify the bundle and its pinned head as in §7.
`hirsel lock` admits the verified entries even with an empty store. A complete stored
closure needs no archive file. Never open a URL, registry or Git repository. A Git
binding still requires its commit record. Without `--locked` the command writes a
derived lock that differs, as in update mode.

An offline request makes zero network connections and zero DNS queries. This includes HTTP
remote cache reads, offers and background uploads; a `file://` remote cache makes no
connection and stays in use ([CLI, portable compilation cache](cli.md#portable-compilation-cache)).

**`--frozen`.** Packages resolve exactly as under `--locked --offline`. The request may still use
the configured Depot and worker pool ([CLI, local builds and default test offload](cli.md#local-builds-and-default-test-offload)), because
neither changes what the lock selects; only `--offline` and `HIRSEL_OFFLINE=1` forbid them. A
refusal names `--frozen` whenever the request is both locked and offline, however it was spelled.

## 9. Diagnostics

A tool refusal is one block on stderr with exit status 2, like every other `hirsel:` error.
A refusal in resolution or in `pack`'s staging comes before the commit point (section 8), so
the command writes no lock and no build output. The only thing a refused command can leave
behind is store entries that were fetched and verified before a later step refused, as under
`--locked` with a stale lock; an entry is named by its content, so keeping it is harmless.
Manifest refusals
name the manifest path as the command reached it, then a colon; a manifest inside a git
commit is named by its snapshot path (GIT-1), and every row below that names a manifest
applies to it unchanged. A refusal that is not about
one manifest starts with `hirsel:` alone. The `…` below stand for the values of the case.
Roots are always written in full.

| case | diagnostic |
|---|---|
| unknown field | `hirsel: <manifest>: Invalid("unknown field") at <schema path> (bytes <start>..<end>)` |
| bad field | `hirsel: <manifest>: <dotted.key>: <what is wrong>`, for example `package.name: "Acme.dev/json" is not a scoped or local name`, `package.version: "1.04.0" is not MAJOR.MINOR.PATCH[-PRE]` |
| bad path | `hirsel: <manifest>: sources: "<path>" breaks the path rules: <which rule>`, the rule one of `bad component "<c>"`, `component over 255 bytes`, `path over 1024 bytes`, `does not end in .hirsel` (or `.a` for an archive) |
| case collision | `hirsel: <manifest>: <field>: "<a>" and "<b>" differ only in case`, with `<field>` `sources` or `foreign.<module>` for the later path, in the tree order of section 1 |
| file as directory | `hirsel: <manifest>: <field>: "<a>" is a file and also a directory of "<b>"` |
| directory spelling | `hirsel: <manifest>: <field>: "<a>" and "<b>" spell directory "<d>" differently` |
| one file, two rows | `hirsel: <manifest>: foreign.<module>: "<file>" is named by two archive rows` |
| source missing | `hirsel: <manifest>: sources: "<path>" does not exist` |
| path escapes | `hirsel: <manifest>: sources: "<path>" resolves outside the package`, for an absolute path, one that begins with `../`, a link that leaves the package, or a local link loop, which the host refuses the same way |
| not a regular file | `hirsel: <manifest>: sources: "<path>" does not resolve to a regular file` |
| no containment | `hirsel: <manifest>: sources: "<path>" cannot be opened relative to the package directory on this host` |
| archive file | the four rows above with `foreign.<module>: archive "<file>"` in place of `sources: "<path>"` |
| member pin | `hirsel: <manifest>: foreign.<module>: archive "<file>" for <target> does not match its pin: expected sha256 <E>, found sha256 <O>` (when the member's root is computed), with `; it is a Git LFS pointer, and hirsel does not fetch LFS content` appended when the found bytes are one (GIT-5) |
| no sources | `hirsel: <manifest>: sources: a package lists at least one source` |
| member outside | `hirsel: <root manifest>: workspace.members: "<dir>" resolves outside the workspace` |
| member missing | `hirsel: <root manifest>: workspace.members: "<dir>" has no hirsel.hdata` |
| path dependency | `hirsel: <manifest>: dependencies.<alias>: "<path>" resolves outside the workspace; put both packages in one workspace`, or `has no hirsel.hdata`; `path not a member` below for one that names no listed member |
| member claimed | `hirsel: <root manifest>: workspace.members: "<dir>" belongs to the workspace at <other root manifest>` |
| output alias | `hirsel: --output <path> is an input of this command` (a manifest, a captured file, the lock or a store entry, compared by file identity) |
| no lock in this mode | `hirsel: --locked needs a workspace lock; <what was given> has none` (or `--frozen`) |
| two dependency forms | `hirsel: <manifest>: dependencies.<alias>: give exactly one of path, root, workspace or a toolchain major` |
| no package | `hirsel: <manifest>: dependencies.<alias>: "<alias>" is not a toolchain package; give package = "<scoped name>"`, or `a toolchain binding takes no package` |
| local published | `hirsel: <manifest>: dependencies.<alias>: <name> is a local name, which only a workspace member has` |
| bad authority | `hirsel: <manifest>: dependencies.<alias>.authority: "<kind>" is not a capability kind`, or `names <kind> twice`, or `a toolchain binding takes no authority` |
| bad selection | `hirsel: <manifest>: selections: <what is wrong>`: `only the workspace root's manifest selects`, `"<id>" is not a scoped identity`, `<id> is a member of this workspace`, or a published-form refusal of this table in its words |
| two sources | `hirsel: <manifest>: dependencies.<alias>: give at most one of url, archive, git or registry` |
| git fields | `hirsel: <manifest>: dependencies.<alias>: <field> needs git`, for `rev`, `ref` or `dir` without `git`, and `git needs rev` |
| bad git field | `hirsel: <manifest>: dependencies.<alias>.<field>: <what is wrong>`: for `git`, `"<url>" is not an https:// URL`, `has user information`, `has a query` or `has a fragment`; for `rev`, `"<r>" is not a full commit id of 40 or 64 lower-case hex digits`; for `ref`, `"<r>" is not refs/heads/<name> or refs/tags/<name>`; for `dir`, `"<d>" breaks the path rules: <which rule>` |
| git package missing | `hirsel: <manifest>: dependencies.<alias>: <source> has no hirsel.hdata`, or `<source> is a workspace root, not a package` |
| reaches submodule | `hirsel: <snapshot manifest>: sources: "<path>" reaches submodule "<entry>", and hirsel does not fetch submodules` (and the `archive file` and member forms) |
| bad pack | `hirsel: <id>: <source> sent a bad pack: <first failure>`, the failure one of `bad header`, `checksum mismatch`, `truncated at <offset>`, `trailing bytes at <offset>`, `object <oid> is a SHA-1 collision attack`, `delta base <oid> is not in the pack`, `delta base at <offset> is not an earlier entry`, `commit <rev> is not in the pack`, `object <oid> is not in the pack`, `object <oid> is a <type>, not a <type>`, `object <oid> is not a well-formed <type>`, `tree <oid> has mode <mode>`, `tree <oid> names "<entry>" twice`, `object at <offset> inflates to <n> bytes, not <m>`, `over the limit of <limit>` with `<limit>` one of `<archive byte limit> object`, `<object count limit> objects`, `<inflated pack limit> inflated` or `<delta depth limit> delta links` |
| git protocol | `hirsel: <id>: fetching <source> failed: <cause>`, with the causes of GIT-7 and GIT-8 in their words: `the server does not speak Git protocol version 2`, `the server's object format is <f>, not <g>`, `the server would not send commit <rev>`, `redirected to <url>, which is not https`, `redirected to <url>, which is not a Git endpoint`, `too many redirects`, `the server answered <status>` (any status other than 200 on a request, 401 and 403 aside), `the repository does not exist or requires authentication; no Git credential was sent`, `the server answered with Content-Encoding <coding>`, `the server sent an unexpected <name> section`, `the server sent nothing for <read idle timeout>`, `the response is over the limit of <limit>` with `<limit>` `<advertisement limit>`, `<reference listing limit>`, or `<archive byte limit>; hirsel fetches the whole commit, so a repository whose commit is larger cannot be a git source` (GIT-7 step 2), `over the limit of <received byte limit> received` (GIT-6), `the server said: <text>` |
| toolchain major | `hirsel: <manifest>: dependencies.std: the toolchain has std@1, not std@<n>` |
| declared core | `hirsel: <manifest>: dependencies.core: core@1 is bound in every package and is not declared` |
| path not a member | `hirsel: <manifest>: dependencies.<alias>: "<path>" is not a member of the workspace at <root manifest>; list "<dir>" in its members` |
| member identity | `hirsel: <manifest>: dependencies.<alias>: <path> is <other>@<m>, not <package>@<major>` |
| not listed | `hirsel: <manifest> is inside the workspace at <root manifest> but is not one of its members` |
| root is no package | `hirsel: <root manifest> is a workspace root, not a package; name a member directory` |
| member cycle | `hirsel: the members' path bindings form a cycle: local/a@1 -> local/b@1 -> local/a@1`, starting at the smallest identity on the cycle |
| inherit missing | `hirsel: <manifest>: dependencies.<alias>: the workspace declares no <alias>` |
| no source | `hirsel: <id> sha256:<P> is not in the package store and its binding names no source` |
| publish, unlogged dependency | `dependency <id> [version] has no authenticated release locator at <origin> for expected root sha256:<P>. Publish the dependency with this root to <origin> first.` |
| archive outside | `hirsel: <manifest>: dependencies.<alias>: archive "<path>" is not inside the workspace root`, followed by the two recovery options under [Adding a dependency](#adding-a-dependency) |
| archive incomplete | `hirsel: <id>: <source> is not a package archive: closure lacks sha256:<P>, which <binder> binds as <name>@<major>`, the first missing edge in the walk |
| archive extra | `hirsel: <id>: <source> is not a package archive: closure holds sha256:<Q>, which nothing in it binds`, the least such root |
| fetch mismatch | `hirsel: <id>: <source> holds sha256:<Q>, but the binding pins sha256:<P>` |
| fetched identity | `hirsel: <id>: sha256:<P> is <other>@<m>`, for every edge whatever the content's origin |
| malformed | `hirsel: <id>: <source> is not a package archive: <first decoding failure>`, the failure in the words of section 1, or `cut short or damaged` for an archive that ends early, and `<source>` the archive or url the bytes came from |
| fetch failed | `hirsel: <id>: fetching <url> failed: <cause>` |
| fetch count | `hirsel: <id>: <source> causes more than <nested fetch count limit> fetches` (GIT-6) |
| diamond | `hirsel: <id> is bound to more than one root:` then one line per edge, in path order, each `  <path> = sha256:<root> exact`, `  <path> = sha256:<root> floor <bound version>` or, for an edge the toolchain binds, `  <path> = sha256:<root> toolchain`, then, when the toolchain binds one of them, `the toolchain binds sha256:<root>;` and either `the exact edges of <binder>, <binder> must name that root, or use another toolchain`, or without such binders `name that root under selections, or use another toolchain` when every edge accepts it, else `the toolchain binds sha256:<root>, which not every edge accepts; use another toolchain`; otherwise either `to choose one root for every edge, run: hirsel update <id>` when some root of these edges is accepted by every edge (section 5), or `no single root satisfies every edge; the exact edges of <binder>, <binder> must name one root`, naming each binder of an exact edge, in path order |
| exact edge displaced | `hirsel: <id> is bound to sha256:<Q> (<by>), but <path> pins sha256:<P> exactly`, with `<by>` `selected in <root manifest>` or `the member <dir>`, then a remedy naming the binder and the chosen root and version |
| selection below a floor | `hirsel: <id> is bound to <version> sha256:<Q> (<by>), but <path> requires at least <bound version>`, and for major 0 `requires <bound version> or a later 0.<minor>.x` |
| two roots for one version | `hirsel: <id> <version> is two roots:` then `  <path> = sha256:<A>` and `  <path> = sha256:<B>`, in path order |
| missing lock | `hirsel: hirsel.lock is missing under --locked; run hirsel lock` (or `--frozen`) |
| stale lock | `hirsel: hirsel.lock is stale under --locked:` (or `--frozen`) then the change lines of section 8 and the command to refresh the lock |
| offline, absent | `hirsel: <id> sha256:<P> is not in the package store, and --offline does not fetch (source <source>); run hirsel fetch .` (or `--frozen`, or `hirsel build` for a build without `--remote`) |
| offline, damaged | `hirsel: <id> sha256:<P> is damaged in the package store, and --offline does not fetch (source <source>); run hirsel fetch .` (named as above) |
| offline, missing Git commit record | `hirsel: missing Git commit record for <source> at sha256:<P>; run hirsel fetch .` |
| bad compressed entry | `hirsel: <id>: <source> is not a package archive: bad compressed entry <i>: <rule>`, the rule one of `not one Zstandard frame`, `no content size`, `content size <n> over <content byte limit>`, `window <n> over <window limit>`, `needs a dictionary`, `checksum mismatch`, `inflates to <n> bytes, not <m>`, `entries inflate past <archive byte limit>` (section 7) |
| pack, local | `hirsel: <manifest>: <name> is a local name. Offline packing requires a scoped name such as example.com/pkg. Registry enrollment is only required to publish.` |
| pack, displaced edge | `hirsel: pack: <binder> binds <id> sha256:<P> exactly, but this workspace builds it with sha256:<Q>; republish <binder> against sha256:<Q> or select sha256:<P>` |
| pack, check failed | the diagnostics of `hirsel check` for the member, then `hirsel: pack: <manifest> does not check; nothing was written` |
| authority exceeded | `hirsel: <manifest>: dependencies.<alias>: <id> reaches <Kind>[, <Kind>…], which authority = [<kinds>] does not grant`, then one line per extra kind, `  <Kind>: <export> -> … -> <operation>`, the least witness path in definition order (section 11) |
| authority unresolved | `hirsel: <manifest>: dependencies.<alias>: <id>: what <definition> reaches cannot be resolved: <cause>`, and an absent `authority` counts as the empty list (section 11) |

`hirsel: <root manifest>: selections.<id> selects sha256:<P>, which no edge of the closure names; hirsel update removes it` is a warning on stderr, not a refusal; the build goes on without the row.

Manifest refusals follow workspace member order. Unknown labels in the same record are
reported in key order using their byte intervals. Diagnostic paths use schema field names. The first refusal of a later resolution step is the only one shown.

Escape server text and tree fields with the lock's string escapes (§8). Truncate
at the diagnostic text limit. Server-controlled bytes never produce terminal
control sequences.

`hirsel add` (section 12) adds these refusals, each exit 2 with nothing written (the store may
hold verified entries):

| case | diagnostic |
|---|---|
| add, locked | `hirsel: <manifest> needs to be updated but --locked was passed` (or `--frozen`: the flag actually given) |
| add, root differs | `hirsel: <id>: fetched root differs from --root`, then `  fetched: sha256:<Q>`, `  expected: sha256:<P>` and `  source: <url or archive>` |
| add, source rebound | `hirsel: <source> is already bound to another root`, then `  bound: sha256:<P>`, `  fetched: sha256:<Q>` and `to take the fetched root, run: hirsel update <alias>` |
| add, manifest changed | `hirsel: <manifest> changed while hirsel add ran; nothing was written` |
| add, local and workspace | `hirsel: <manifest>: dependencies.<alias> is bound here to another package, root or source than the workspace binding; remove one of them first`, then both bindings |
| add, inherited | `hirsel: <manifest>: dependencies.<alias> inherits the workspace binding; pass --workspace to change it for every member that inherits it, or remove { workspace = true } here first`, for a plain `add` of another source or root |
| add, pinned elsewhere | `hirsel: <name>: no eligible registry release`, then `<id> <version> sha256:<Q> is blocked because <binder> -> <id> pins sha256:<P> exactly` and `to move every binding of <id>, run: hirsel update <name>@<version>` |
| add, alias taken | `hirsel: <manifest>: dependencies.<alias> already binds <id>; pass --as to choose another alias` |
| add, root absent | `hirsel: sha256:<P> is not in the package store` |
| add, toolchain | ``hirsel: no toolchain supplier for <id> in <place>. It supplies <ids>. Run `hirsel upgrade` to get a newer toolchain.`` The second sentence lists the other majors of the same package that this toolchain supplies and is absent when there are none. |
| add, local | `hirsel: <id> has a local name; only a workspace member can have one` |
| add, not a member | `hirsel: <dir> is not a member of this workspace`, then the SOURCE forms (§11) |
| add, bad source | `hirsel: <SOURCE> is not a SOURCE form`, then the SOURCE forms (§11), for a `SCHEME://` other than `https://` and `git+https://`; a malformed `sha256:` root or registry version names the part instead |
| add, bad git source | `hirsel: <SOURCE> is not git+https://HOST/PATH[?dir=DIR][#REF] or github:OWNER/REPO[/DIR][@REF]: <which part>`, for a scheme after `git+` other than `https`, a query other than one `dir=`, a `dir` or `DIR` that breaks the path rules, user information, an `OWNER` that is not `[A-Za-z0-9-]+`, a `REPO` that is not `[A-Za-z0-9._-]+` or is `.` or `..`, a `HOST` that is not lower case, an empty `REF`, or a `REF` that is not a Git reference name; then the SOURCE forms (§11) |
| add, no such ref | `hirsel: <git> has no branch or tag <REF>`, then `; a commit needs all 40 digits` (64 in a SHA-256 repository) when `REF` is at least 4 hex digits and shorter than that |
| update, commit pin | `hirsel: <manifest>: <table>.<alias> is pinned to commit <rev>, which does not move`, then `  to follow the default branch, run: hirsel add <SOURCE> --as <alias>` with the row's `--allow`, `--test` or `--workspace`; `run in <dir>` when the row belongs to another member. A local repository gives `  to pin another commit, run: hirsel add <SOURCE>#COMMIT --as <alias>` |
| add, ref offline | `hirsel: cannot look up <SOURCE> offline; name a full commit id` |
| update, ref offline | `hirsel: cannot update <alias> offline` |
| add, ambiguous ref | `hirsel: <git>: <REF> names both refs/tags/<REF> and refs/heads/<REF>; write the full name` |
| add, not a commit | `hirsel: <git>: <REF> names a <type>, not a commit` |
| add, no HEAD branch | `hirsel: <git>: HEAD names no branch; give a branch, a tag or a commit` |
| add, ref moved | `hirsel: <git> <ref> moved:` (a tag) or `hirsel: <git> <ref> now names another commit:` (a branch), then `  bound: <rev> sha256:<P>`, `  fetched: <rev> sha256:<Q>` and `to take it, run: hirsel update <alias>` (GIT-11) |
| add, virtual root | `hirsel: <root manifest>: no package manifest here; pass --workspace to declare it for the workspace` |
| add, no workspace | `hirsel: <manifest>: no workspace record; hirsel add does not create a workspace boundary` |
| add, root on a store source | `hirsel: --root applies to a fetched source: an https:// URL, a .hpkg archive, or a git+https://, git+file://, PATH@COMMIT or github: source; a sha256: source already names its root` |
| add, root on a toolchain or member source | `hirsel: --root applies to a fetched source: an https:// URL, a .hpkg archive, or a git+https://, git+file://, PATH@COMMIT or github: source; a toolchain package or member fetches nothing` |
| add, root on a registry source | `hirsel: --root applies to a fetched source: an https:// URL, a .hpkg archive, or a git+https://, git+file://, PATH@COMMIT or github: source; a registry release is bound to its logged root, so name it exactly as NAME@VERSION` |

Resolution refusals (diamond, member and root, cycles) are the rows above, reported against the
edited manifests before anything is written. A failure after `add` has renamed a manifest is
exit status 1, not a refusal: its block names what was committed, what was not, and the command
that completes it (the same `hirsel add` again). A partial cache write (section 7) is exit 2
with `cache: partial` and the I/O error.

## 10. Keys, reuse and the recipe

A source locator, including a Git commit, reference or directory, enters no reuse
key. Reuse a body check only for the same body bytes, signature closure, lookups
and environment. The environment includes the compiler, `core`, each package's
identity, version, effective aliases and foreign stamp. Include the complete source
inventory (paths, module components and bytes) of each published package and
each member coalesced with a published pin. Asset-only changes alter P and
dependent pins while preserving checker reuse, image keys, foreign stamps and R.
Verification and publication still require the exact roots. Ordinary member files contribute their bytes without adding
a package-wide root. These reuse keys do not enter code addresses (PROG-10).

**Foreign inputs.** For members and published packages, the foreign stamp covers
the module count, each module path and symbol prefix in §1 order, and every target
row in target order, including target, pin, length and SHA-256 of the captured
bytes. Removing a foreign marking or changing any row, even for a different
target, invalidates checks, images and reach results for the old environment.
Reach results must include the FFI-8 foreign summary. Compiled calls depend on
the callee's address and its relocated C symbol. A warm link checks the captured
archive against its pin before invoking the linker, as a cold link does (FFI-3).

**The recipe.** R covers every reached body and annex, the foreign leaves needed
to recompute addresses and the digests of linked archives (FFI-3). For the same
closure, target, backend, grants, root limit and place count, equal source content
gives the same R across hosts, store paths and member or published origins.

**Images.** A package's image stamp covers identity, version, effective aliases
and bindings (by identity and child image key), foreign stamp, and, in §1 file order,
each logical file name, module path, parse mode (source or test) and bytes. Use
the same capture for site names and the stamp. A rename changes the stamp even
when the module and bytes match. A warm build must report the same site names
and produce the same R as a fresh build.

### Package images

A **package image** is the checker's complete, accepted result for one published
package in one environment: its declarations, summaries and layout recipes,
checked generic templates, non-generic CoreIR, constants, and source and site
tables. It is a cache artifact. It can always be rebuilt from the package's `C`
and its children, and deleting one loses nothing.

**Which packages.** Every package with a published root has its own image, and
so does every installed toolchain library other than `core` and `std`
(`runner`, `store` and the rest of an installation's `core-packages`). A
toolchain library has no root: its stamp is taken from its installed content,
and each toolchain library it binds enters its key by image key, like any
other child. The toolchain packages (`core`, and `std` when the closure selects
it) form one toolchain image, as they do today. A workspace member without a
root has no image; a request checks it from its captured source over the
images of its closure.

**The key.**

```text
image key = SHA-256("hirsel.package-image-key.v1",
                    compiler, format, stamp, toolchain, children)
```

`compiler` is the checker identity: the compiler identity over the bundle every
host shares, without a host's code generator library, so one compiler gives one
key on every host. `format` is the image format version.
`stamp` is the package's image stamp above. `toolchain` is the toolchain's
content identity: the checker identity and, for each toolchain package, its
id, the logical id of each source and that source's content hash. It names no
checkout path, source locator or image root, so one toolchain gives one
identity on every host and in every checkout. `children` lists, in alias
order, each effective binding's alias and the image key of the package it
selects. The hash is the
repository's framed hash. The key is recursive: a changed child image key anywhere
below a package changes that package's key and the key of every package above
it, and changes no other key.

The key names no target, host, store path, workspace, source locator, signer
or authority ceiling. One image serves every supported target: it holds each
target-dependent constant for all of them and the complete foreign table of
the foreign stamp. A request selects its target when it lowers and links.

**The producer's namespace.** The producer checks the package in the namespace
its key names and no other: its own files, the toolchain image and the images
of its effective bindings. No other package of the requesting workspace is
visible, so a lookup, a missing name or an ambiguity inside the package
resolves the same way in every workspace that selects the same key. A
reference to a child is stored by the child's definition identity (PROG-1).
Ordinals, page numbers and reader indexes are private to one image and never
cross from one to another.

**Generic instances.** An image holds its package's templates and the instances
its own non-generic code reaches, including instances of a child's template.
An instance a later consumer needs is checked and lowered in that consumer: in
its image if it is a published package, otherwise in the request. Equal
instances in two images have equal code addresses (PROG-10) and assemble once.

**Composition.** A request resolves its closure (§5), computes each key from
the leaves up and opens each image by key. A miss produces the image, children
first, and publishes it before use. Only a complete accepted check publishes;
a package with a diagnostic or a resource stop has no image and the request
reports the refusal from source. A request that composes images gives the same
diagnostics, site names, descriptors, authority verdicts and R as the same
request checked entirely from source.

**Authority.** An image records the kinds each definition's own code reaches.
It records no ceiling. Each request applies its own dependency rows to those
facts (§11), so two workspaces with different ceilings share one image and
each gets its own verdict.

**Storage.** Images live in the user's content store
([CLI, native build options](cli.md#native-build-options)), shared by every workspace of the
user. A record under the image key names the image root; the root names every
page by its digest. The **image digest** is the digest of the root. Publication
is atomic. Two producers of one key publish the same bytes, so either may win.
A missing or damaged page, a root of another format or a root stored under
another key is a miss, and the image is produced again. No workspace keeps a
dependency image of its own, and no image is keyed by a workspace's whole
dependency set.

**Shipped images.** An installation carries the image of each of its toolchain
libraries in `core-packages/images/<key>`. The toolchain build produces them
with the compiler it installs, over the installed `std` image, after the
library archives are in the installation. A request opens that directory by
key before any store it may write, and never writes it. A shipped image counts
as checked by this host: the key names the compiler and the toolchain image,
so the only shipped images a compiler can open are the ones its own toolchain
build checked. An installation without them loses nothing; each library is
checked once into the request's own store.

**Determinism.** For one key, the image bytes are equal on every supported
host and in every checkout. An image holds only what its root names: the
producer's own check records stay out of it, and its pages are named under
its key, never under a request's snapshot. A request that holds an image for
a key and is offered another with a different digest keeps its own, refuses
the other and reports both digests.

**Received images.** A build or test request may take a package image from a
remote cache under the trust rules of
[CLI, remote cache](cli.md#remote-cache). A received image is kept apart from
the images this host checked. Every result derived from one (an image above
it, a body check, a request record, an object, a link) records the builders
whose images it rests on, and is used only while each of them is still
trusted for checking. The launcher, the runner host, a pack host and the
`Compiler` service open no remote and use only images their own host checked
or their own toolchain shipped.

## 11. Dependency authority

`hirsel add SOURCE...` accepts several sources as one edit. It resolves and checks
the proposed bindings together before writing the manifest and lock. A refused
source leaves both files unchanged. With several sources, each uses its default
alias. `--allow` lists the kinds they reach together: each row gets only those its own
package reaches, and a listed kind that no source reaches is refused. `--as` and
`--root` take a single source.

Each dependency row's `authority` bounds the kinds its package may reach.
Omitting the list gives an empty ceiling. Check every command that lowers CoreIR,
including `check` and `pack`, with the same verdict on reused images and records
as on a fresh check. Only launch grants and capability parameters supply authority
at run time.

**Kinds.** The launch grant kinds, without parameters, are `Dir`, `Net`,
`Clock`, `Random`, `Stdout`, `Stderr`, `Stdin`, `Env`, `Process`, `Tasks`, `Args`, `RawArgs`, `Secret`,
`Foreign`, `Exec`, `HostExec`, `ControllingTerminal`, `Cred`, `Compiler`, `Loader`, `Places`, `Ref`, `Seed` and `Telemetry`. `Places` and `Seed`
are separate kinds: code that reads its own Place's seed reaches `Seed` and not `Places`, which
provides the declared rights over Places in a configuration. Loading an entry or creating a slot
through a designated pool reaches `Loader` ([PACK-14](packing.md#pack-14-loading-and-calling-an-entry)). Checking through the explicit PACK-3
capability charges `Compiler`, including through a library. List each kind at most once, in any order; any other
string is refused (`bad authority`, section 9). A list never narrows a parameter: `Dir` covers
every directory the code is given, and `Foreign` every foreign interface.

A dependency that calls `places.call` on a supplied `places.Ref[A, R]` needs only
`authority: [Ref]`. A dependency that also creates the reference with `places.ref` needs
`Places`. Under [CAP-10](capabilities.md#cap-10-reachability), `authority: [Places]` covers
both kinds. The library card still records each kind the dependency reaches.

**Operations.** A provider operation reaches every grant kind exercised by its
authority operands. Signing with a secret and a random provider reaches both `Secret`
and `Random`. An operation on a `Dir`, or on a file, entry list or lock
opened from one, is `Dir`; on a `Net`, or a socket, listener, datagram, UDP or TLS stream or
resolver made from one, `Net`; a clock reading or wait, `Clock`; filling bytes from `Random`,
`Random`; writing standard output or error, `Stdout` or `Stderr`; reading standard input,
`Stdin`; reading or narrowing the environment, `Env`; a process stop or trigger, `Process`; a
secret's sealing, keyed hash, derivation, signature or exchange, `Secret`; a credential fetch,
`Cred`; spawning or narrowing through a launch profile, `Exec`; starting a host command, `HostExec`; and reading the controlling terminal, `ControllingTerminal`.
Waiting on or signalling a child process counts as the kind that started it.
Optional `Until` deadlines on another operation do not add `Clock`; only explicit clock
operations and `ProvideClock` count as `Clock`. A virtual
provider's constructor (`Provide*`) counts as the kind it provides, though it only stands in
for one, so a provider package is listed as reaching what it can impersonate; the card says
which of its kinds are provided (below). An operation on a cell, port or call that the program
made itself with such a constructor has no kind, nor has an operation that takes no
capability, such as sealing a packet with a key the program holds. Reaching a native foreign
function, one with no body in its package (FFI-2), is `Foreign`. A Wasm module's function
(FFI-10) reaches no kind; it stays in the card as a note.
A function that makes a resource, or takes ownership of a value holding one, reaches the
operations of the resource's `drop` body.

**Reach.** For a package B, `reached(B)` is the set of kinds of the operations in the instances
that B's instances reach, where reaching follows each direct call and each reference to a
function, from every instance whose defining package is in B's closure, and stops at an
instance defined outside it. An instance's defining package is the package of its definition
path (`Identity.definition`), not the package that asked for it, so:

- a closure, or a trait implementation, that a caller passes into B is defined in the caller's
  package and charges the caller, not B, even when B calls it;
- a generic function of B instantiated by a caller is B's instance, and its operations charge
  B; when the analysis cannot tell which package chose a type argument, it charges the generic
  function's own package, which can only over-count;
- a capability handle that B's code uses through `std` charges B, because `std` is in every
  closure: `std`'s file operations are in `reached(B)` exactly when B's code calls them;
- a call through a function value adds no edge, because the value's definition is charged where
  it was written; a call through the runtime (`Callee::Runtime`) adds the runtime function's
  own operations.

A selected member's declarations in `tests.sources` do not serve as roots for its consumers:
those files are absent from the bound package. Calls from tests still materialize ordinary
exports and their generic instances, whose operations charge their defining packages.

Reachability has no step budget. A definition with unresolved reach makes every
package that reaches it **unresolved**. Refuse it under every list (`authority
unresolved`, section 9);
there is no wildcard kind that admits it.

**The check.** For every row R of the workspace that binds a package B, whether a member's,
a published or a git row, R's list must cover every kind in `reached(B)`. The row's own list is the
only ceiling, so a member that binds B directly can narrow what a deeper binding of B allows,
and no row widens another. A refusal names the row, B, each extra kind and its least witness
path from an export of B to the operation (`authority exceeded`, section 9). A toolchain
binding has no list and is not checked: the toolchain is trusted as a whole. `core` and `std`
are in every closure and are not rows.

The list belongs to a binding, not to an export. A member that imports only B's types or entry
descriptors still binds all of B, so every root of B counts and B's whole reach is checked
against that member's row. A package whose descriptors are imported by consumers that should not
grant its authority keeps them in a package of their own, which the authority-holding package
and its consumers both bind.

A row's list is not part of `C` (section 1), so a published package's root says nothing about
any consumer's ceiling, and changing a list changes no root and no key of section 10. The
check's result is recomputed from the checked program, which those keys already cover.

**The card.** `hirsel audit` prints one card per bound package, and
`hirsel update` prints the change of each card it causes (section 12).
A card holds three facts:

1. **Carried authority**: each export of B whose parameters or results hold a capability, a
   handle or a function value, with the kinds of the capabilities it takes. This is authority
   a caller hands B on purpose.
2. **Reached kinds**: `reached(B)` per export, with the provided kinds marked, and the Wasm
   modules B reaches. Every reached kind has one **witness path**, for the package and for each
   export: the least path in definition order from an export to an operation of that kind.
   One function builds every witness path, so the package's paths are the ones
   `authority exceeded` prints (section 9).
3. **Verdict**: `pure` when `reached(B)` is empty and no export carries authority;
   `conditional` when `reached(B)` is empty but some export takes a capability or a function
   value, so what happens depends on what the caller passes; `unknown` when reach is
   unresolved. Otherwise the verdict is the list of reached kinds.

The **per-export diff** compares two cards export by export: an export that appears or goes, a
kind that appears or goes in its reached kinds or carried authority, and a changed verdict.
A kind that appears in an export's reached kinds is printed with its witness path in the later
card. The diff compares kinds, and kinds are coarse (**Kinds**, above: a list never narrows a
parameter, and `Dir` covers every directory the code is given), so it shows a new kind and
never a wider directory, address range or foreign interface under a kind already reached.
`hirsel update` prints it for each package whose root it changes, before it writes anything,
and a diff that adds a kind outside the row's list is the `authority exceeded` refusal, so an
update never widens authority silently. `hirsel update` never edits a list; widening one is a
manifest edit the user makes. `hirsel audit --since REV` prints it for the workspace's own
packages between a Git revision and the working tree (section 12).

## 12. Commands

| command | does |
|---|---|
| `hirsel lock [DIR]` | resolves the workspace and writes the lock; each `git` row's root is the one its `rev` packs to, fetched when no commit record names it (GIT-12) |
| `hirsel fetch [DIR]` | resolves the workspace and fills the store with every published root of the closure, building nothing |
| `hirsel vendor [DIR] (--output STORE \| --archive FILE)` | exports the effective published roots to a clean workspace-local package store or to one closure archive (section 7) |
| `hirsel vendor info [DIR] --json` | prints the closure archive's cache key, or the reason to skip the cache (section 7) |
| `hirsel vendor import [DIR] --archive FILE --package-store STORE` | verifies a closure archive against `hirsel.lock` and installs it as a new package store (section 7) |
| `hirsel pack [DIR] --output FILE` | makes the checked offline archive of the member at DIR (section 6) |
| `hirsel prepare-closure ARCHIVE --output FILE --max-bytes N --max-packages N` | verifies and copies the archive for guest compilation (section 7) |
| `hirsel publish [DIR\|FILE.hpkg] [-o LOGGED.hpkg] [--workspace] [--source-commit HEX]` | see [registry publication](registry.md#5-client-selection-and-transport) |
| `hirsel inspect DIR\|ARCHIVE.hpkg\|DEPENDENCY` | prints the selected package's public interface by default; `--module` and `--filter` select from it |
| `hirsel inspect DIR --effects [--save FILE\|--since FILE] [--json]` | checks production definitions for [changes in waiting and allocation](cli.md#comparing-checked-effects) |
| `hirsel inspect --binary FILE [--json]` | prints the [policy an executable embeds](cli.md#embedded-policy) without running it |
| `hirsel inspect DIR --driver [--json]` | refused with exit 2: this toolchain does not print the driver a program selects |
| `hirsel new DIR\|SCOPED_NAME` | writes the [new package](cli.md#creating-packages) manifest, sources, tests and first lock |
| `hirsel init [DIR]` | sets up a package in an existing directory, or with `--migrate` moves a flat package's listed sources into `src/` and `tests/` ([CLI](cli.md#setting-up-an-existing-directory)) |
| `hirsel add SOURCE... [--test]` | binds dependencies in a manifest and updates the selected lock |
| `hirsel pkg pin DIR [MODULE] [--json]` | [updates foreign file pins](#updating-foreign-file-pins) in one local manifest |
| `hirsel update [ALIAS\|ID[@VERSION]]` | re-reads sources and selects one root per identity (below) |
| `hirsel remove ALIAS [--test]` | drops one dependency row and the lock rows only it reached (below) |
| `hirsel audit [DIR] [--release]` | prints each bound package's binding, tested root and card (section 11) |
| `hirsel audit [DIR] --since REV [--release]` | prints the per-export diff of the workspace's own packages since a Git revision (below) |

Inspect a dependency by its alias from the package that declares it: run the command in that
package's directory and name the alias. A directory of that name that holds a manifest is
inspected instead. The interface of a published or toolchain dependency is read from its pinned,
verified content, and a member's from its sources.
An archive supplies its head package and verified dependency closure. It is verified before
anything is printed, and it takes no lock, so `--locked` and `--frozen` refuse one. `--unused`
and `--dependents` search the definitions of a package directory, and refuse an archive.
An explicit local archive path may have a toolchain package as its head.

`--locked`, `--offline`, `--frozen` and `--package-store DIR` apply to `check`, `build`, `run`,
`test`, `inspect`, `replay`, `sdk`, `lock`, `fetch`, `pack` and `audit`, when the command is given a
package directory. Section 8 defines lock checking and input-mode refusals.
Executable recipes follow [Launch](launch.md#release-recipe-and-host-assembly).

### Updating foreign file pins

`hirsel pkg pin` requires an editable `hirsel.hdata` directly in DIR, either a
package or a workspace with a root package. It reads no dependency or package
store entry. MODULE is the exact key in `foreign`, including any dots. Without
MODULE it visits every entry. For `Native` it hashes the raw file of each
`ArchiveFile` in `archives`, including targets other than the host. For `Wasm`
it hashes the single `file`. A `System` entry has no file to pin.

The command reads all selected files before atomically replacing the manifest.
Only the changed `sha256` string literals differ. An unknown module or any file
read failure leaves the manifest untouched. It writes no lock. Building,
checking, testing and locking never update these pins. See the
[CLI report](cli.md#updating-foreign-file-pins).

### Adding a dependency

The [add command](cli.md#adding-a-dependency) accepts archive URLs, Git sources,
local `.hpkg` files, store roots, bare toolchain identities, listed member
directories and scoped registry names (optionally qualified by major or exact
version). A store root must be present. A toolchain identity must be supplied.
`core@1` is refused because every package already has it.
These two forms and listed members fetch nothing. An archive inside the workspace
is bound by its path from the manifest (`archive`), its read confined to the workspace. An
archive outside the workspace is verified, its entries put in the package store, and its
head bound to the store (`locator: Store`), so `--package-store` must hold it for later
commands. `lock`, `fetch`, `add`, `update` and `remove` put the entries of every bound
archive they read in the package store. See [HDATA bindings](hdata.md#dependency-bindings)
and [Git sources](#git-sources).

To distribute an archive with the workspace, keep the archive inside the
workspace root and bind it with a relative path. For an external archive, the
manifest author removes the invalid binding and runs
`hirsel add <external.hpkg> --as <alias> --root <expected-root>` from the owning
package. Pass any previously approved authority kinds with `--allow` to preserve
the binding's ceiling. Make the verified package store available on build hosts.

The package and major come from the fetched head, or the member's manifest. The alias is the
last component of the package name (`json` for `acme.dev/json`) unless `--as ALIAS`
gives another, which must be a module path component; an alias the manifest already uses for
another identity is refused (`add, alias taken`), so two packages named `json` from two hosts
are bound side by side by giving one of them `--as`. A head with a local name is refused
(`add, local`). `--root` names the head
root the archive must have (`Root::of` its head bytes, section 1), or the root the commit
must pack to, and applies only to the URL, archive and git forms: it is
a second witness for first use. `--plan` does
everything before publication; verified archives may still enter the store. `--json` prints one
object. `--locked` and `--frozen` refuse; under `--offline` add can read a local archive (§8).

**Which manifest.** Use the nearest package manifest walking up from the working
directory. At a virtual workspace root require `--workspace`. For a registry
name the source key is the routed origin and identity. Verify candidate releases,
status and frames under [registry selection](registry.md#5-client-selection-and-transport),
including its minimum age and exact-version rule. The authenticated release minimum must
fit the least declared `min_hirsel` of members reaching the proposed binding, even for an
exact version (MIN-7). An unused declaration uses the executing release's numeric core;
a local build supplies no bound. Check the edited workspace before any manifest rename.

**Bindings already present.** `add` binds what it is given and never moves a binding it was
not given. The same URL or archive already bound to another root is refused, printing both
roots: other bytes behind one locator are a moved tag or tampering, and taking them is
`hirsel update`'s job (below), which shows the change before it writes. The same git
source, the pair (`git`, `dir`), resolving to another commit is refused the same way and says
whether a tag moved or a branch now names another commit (GIT-11). Another `REF` or a commit
id for the same pair, or a different source for an alias already bound, replaces the binding
and prints the old and new roots: the user named the new source.

**Test dependencies.** With `--test`, add edits the current package's
`tests.dependencies`, creating the test record with empty sources, grants and
runs if needed. The alias and package identity must both be distinct from
the package's production bindings. A test binding belongs to a package, so
`--test` and `--workspace` cannot be combined. Test edits resolve the workspace
with its test edges and publish the manifest and `hirsel.test.lock` together,
leaving `hirsel.lock` untouched.

**Paths and placement.** Resolve input paths from the invocation directory. Write
member and archive paths relative to the [declaring manifest](hdata.md#dependency-bindings).
| Context | Without `--workspace` | With it |
|---|---|---|
| listed member | the member's `dependencies` | the workspace dependency map, then the member's `Inherit`: two operations |
| root that is also a package | its `dependencies` | both tables in the one root manifest: one operation |
| virtual root | refused | declaration only: no member gains an edge, so the lock may stay identical (section 4) |
| package with no workspace record above | its `dependencies` | refused |
| directory not listed, or nested under another root | refused by discovery | refused |

A member that already binds the alias to the same package, root and source and asks for
`--workspace` has its local binding replaced with `Inherit`;
one that binds it differently is refused naming both bindings (`add, local and workspace`).
`--workspace` changes a workspace dependency entry for every member that inherits it, and
prints those members. A plain `add` at a member that inherits the alias is `unchanged` when
the workspace already binds that root and source, and otherwise refuses (`add, inherited`), so
a member never drifts from the shared binding by accident.

**Transaction.** Add and update use the workspace edit and lock rules in §8.

1. Refuse `--locked` and `--frozen` and acquire the workspace root directory lock.
2. Capture the bytes and file identity of each target manifest and the lock.
3. Resolve a Git reference once under GIT-10.
4. Capture the bundle once, whether by HTTPS, a confined read or a commit fetch.
   Apply §7 before admission, including closure checks on children already stored.
   Resolution and admission must see the bytes verified. Stop at the byte limit.
5. Check the independent `--root` witness before checking for a changed source.
   Compare the locator even if the package name changed. Refusal admits nothing.
6. Admit the verified bytes. Section 7 governs partial cache writes.
7. Resolve the proposed manifests together under §5. Report every additional
   fetch, including nested Git sources. Refusal preserves all manifests and the
   lock. `add` never writes selections. Equal aliases, packages, roots and sources
   give `unchanged`; a submitting command still repairs a missing or stale lock.
   When the importing member still uses an unbound package name, `add` checks
   its declared dependencies and their authority ceilings independently. The
   missing binding can be added next. An error in the added package or a missing
   export of a bound package still refuses the edit. A plan stops before publication.
8. Recheck the target manifests against the captured bytes and file identities.
   Refuse any difference as `changed while hirsel add ran`.
9. Commit one manifest atomically and durably: sync the replacement file, rename
   beside the original and sync its directory. Derive and commit the lock from
   the committed manifests (§8).
10. For the two-manifest operation below, commit the member and rederive the lock
    after committing the workspace root.

**Split operations.** Each committed manifest leaves a valid workspace. An
unconsumed declaration creates no edge or lock row. On failure between operations,
report `partial`, exit 1 and name the committed and pending manifests. Repeating
the add completes it with the root step `unchanged`. A crash between a manifest
rename and its lock commit leaves a stale lock. The next unlocked command or add
repairs it; a locked command reports it.

Follow the [HDATA editing rule](hdata.md#editing). Record the URL as
typed (or the constructed GitHub URL), never a redirect target.

**Consent (`--allow`).** `add` writes every non-toolchain row's ceiling as exactly
`authority = [K...]` from `--allow K1,K2`; without the flag it writes `authority = []`.
With several sources a row lists only those of the kinds that its own package reaches.
Re-adding an existing row rewrites its ceiling the same way. When the added package's
compiler-computed authority card reaches a kind `--allow` does not cover, `add` writes
nothing and exits 4 with `code: needs-allow`; the message names the ceiling the row
would need and the exact `--allow` list to rerun with. A package that reaches nothing
binds with no flag. An inexact registry query treats `--allow` as the ceiling and takes
the newest eligible release within it; when none is within it, the newest release's
`needs-allow` stands. Any other ceiling violation is `AuthorityDenied` with the
required list (§11). `add` never prompts and never reads a terminal; under `--json`
every exit writes exactly one receipt object.

For a registry release, `add` shows a consent card before the outcome line, and under
`--json` carries it as `result.consent` on every exit:

```text
example.com/tools 2.0.1   sha256:...   release #7 (preview · unwitnessed)
  scope      example.com · https · generation 1 · grants: 1 owner, 1 publisher
  card       3 exports · reaches Env
  age        96 h (≥ 72 h)   status active   advisories none
warning    confusable: examp1e.com/tools looks like example.com/tools
```

The header names the version, root, release number and mode (`preview` for quorum 0,
otherwise the witnessing operators). The scope line names the channel that proved the
scope, spelled as the [registry evidence](registry.md) `channel` (`forge-org` for a forge
scope `HOST/TENANT`, `https` for a domain's `.well-known` document), its binding generation
in the release log, and its grants counted by role (`owner`, `publisher`). The JSON card uses the registry receipt names: `name`,
`version`, `root`, `release` and `scope.generation` as decimal strings, `scope.proof.channel`,
and `card` with `reach` and `exports`. The card line gives the export count and reach; the age line the age against
`host.registry.min_age_s`, the status and the advisory IDs. A name whose ASCII skeleton
(lowercase, `-` and `_` dropped, `0`→`o`, `1`→`l`, `rn`→`m`, `vv`→`w`, `cl`→`d`) matches
another bound package's, or whose scope's matches a Hirsel scope, gets a `confusable`
warning.

**SOURCE forms.** `hirsel add --help` lists every form with one example, and each refused
`SOURCE` prints the same list after its first line:

```text
Sources:
  https://HOST/PATH                      https://example.com/json-1.0.0.hpkg
  git+https://HOST/PATH[?dir=DIR][#REF]  git+https://github.com/hirsel-lang/codecs?dir=image_core#v1
  github:OWNER/REPO[/DIR][@REF]          github:hirsel-lang/codecs/image_core@v1
  git+file:///PATH[?dir=DIR]#COMMIT      git+file:///src/codecs?dir=image_core#10db31da08f6c22e51d217d4502d215ca1b54582
  PATH@COMMIT                            ../codecs/image_core@10db31da08f6c22e51d217d4502d215ca1b54582
  FILE.hpkg                              vendor/json-1.0.0.hpkg
  sha256:HEX                             sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855
  NAME@MAJOR                             std@1
  SCOPE/NAME[@MAJOR|@VERSION]            hirsel.ai/sqlite@1.2.0
  MEMBER_DIR                             ../libs/util
```

There is no `git:` form; `git:<git>#<rev>` is only the source spelling diagnostics use (GIT-1).

**Git forms.** Each source text has one meaning, decided by its prefix alone:

1. `https://…` is always one package archive fetched by one GET. A repository page such as
   `https://github.com/o/r` is never sniffed or treated as git; it fails as an archive does.
2. `git+https://HOST/PATH[?dir=DIR][#REF]` is a git source. The `git` written is
   `https://HOST/PATH`, without `git+`, the query or the fragment. The only query accepted is
   one `dir=DIR`, with `DIR` under GIT-1's `dir` rule. `REF` is everything after the first
   `#`, taken as written and resolved by GIT-10. There is no `git+http://` or `git+ssh://`
   form; each is refused as `add, bad git source`.
3. `git+file:///PATH[?dir=DIR]#COMMIT` names a commit of the local repository whose git
   directory is found at or above `PATH` (GIT-1), and `PATH` with a trailing `@COMMIT` and no
   `#` means the same. `PATH@COMMIT`, with `PATH` starting `/`, `./` or `../` and relative to
   the working directory, is that form with `PATH` resolved: a `PATH` inside the work tree
   names the package directory `DIR` below the repository's top. `COMMIT` is a full commit id;
   a branch, tag or short id is refused, because a local repository has no reference to update.
   The recorded `git` is `file://` and the repository's canonical path.
4. `github:OWNER/REPO[/DIR][@REF]` is exactly `git+https://github.com/OWNER/REPO?dir=DIR#REF`.
   `OWNER` is `[A-Za-z0-9-]+` and `REPO` is `[A-Za-z0-9._-]+`, and neither is `.` or `..`;
   `DIR` is every component after them up to the first `@`, and `REF` is everything after it.
   Without `@REF` the default branch's tip is taken, and `add` prints the branch and commit
   it chose. `/DIR` always names a directory, and
   never an asset or a package name.

**Output.**

The v1 operator receipt names the requested contract (`plan` or `submit`) and the outcome's
effect. Its `result.plan` includes the added or replaced bindings, authority ceilings, exact
selected roots and versions, lock rows, export differences, and SHA-256 hashes of the files
the edit would write. The receipt also records any fetched input and applicable registry
evidence. Preview and apply use the same plan. The preview has effect `none`, even if the
package store admitted verified content. A partial publication names committed and pending
files. Before replacing any of them, `add`, `update` and `remove` durably record the complete
edit at the workspace root. The next invocation of any of those commands finishes an interrupted
edit under the workspace lock before planning its own request, even when that request is a preview.

### PKG-UX-1: Member dependency delta

Both `add` and `update` compare the identities
reachable from the selected member through effective bindings before and after the
proposed edit. An identity is its name and major. A change of root alone contributes
no addition or removal. An identity already used by a sibling still counts when this
member first reaches it. The starting member and implicit `core@1` are excluded.

Use the captured manifests and prior selections for the before graph. When an update
repairs a diamond, follow each prior bound root until selection settles it. If a
prior archive is unreadable, use its edges and tested roots from a lock row for
the same identity and content root. These rows describe the prior graph. The
proposed graph still requires verified content. If neither source can establish
prior reachability, report the missing identity and root before publication.

`result.plan.graph_delta` is null at a workspace root with no selected member.
Otherwise it is an object with these fields. All identity strings use `name@major`.
Lists of packages and binders use bytewise name order, then numeric major order.

| Field | Contents |
|---|---|
| `added.direct`, `added.transitive` | Arrays of newly reachable identities. Each entry has `id`, `path` and `introduced_by`. A binding from the selected member makes an addition direct even when a longer path also reaches it. |
| `removed.direct`, `removed.transitive` | Arrays of identity strings that cease to be reachable, classified by the selected member's bindings before the edit. |
| `outside` | Array of newly reachable identities supplied by neither a workspace member nor the toolchain. Its length is the number of distinct outside packages introduced. |

Each `path` is an array of identities from the selected member to the addition,
including both endpoints. Use the shortest path, breaking ties by the package order
in §5 at the first differing position. A diamond contributes one addition.
`introduced_by` lists every distinct reachable package that binds that identity
after the edit, including binders on longer paths. The ordinary plan shows the
classification, paths and distinct outside packages. Request `--json` for the
introducing edges. Each non-null `before` or `after` row in `result.plan.locks`
also includes `edges`, the array of bound identity strings from the lock row.
`result.plan.held` lists higher registry releases excluded by the minimum alone, as
`{id, selected, held, requires, declared_by}`. The human plan names the declaration to
change. If no eligible release fits, the edit refuses without changing the manifest or lock.
Neither `add` nor `update` writes `min_hirsel`.

Exit 0 means the requested plan or edit succeeded. Exit 1 means a definitive refusal or
publication failure. Exit 2 means invalid or stale input. Exit 4 means `add` needs
`--allow` (`needs-allow`). Exit 75 means a blocked edit.
An `add`'s `--allow` is its consent, so it is never held. In `update`, a proposed
authority expansion within the declared ceiling holds the edit before
publication. Save its JSON receipt and pass it to
`hirsel op decide @RECEIPT.json --decision FILE`. The
`host_v1.Decision` supplies the exact `plan_digest` and an `Approve` or `Refuse` verdict
with `entries: []` and no `all` field. The publisher resolves the edit again and checks the digest before
writing. A ceiling violation is a refusal.

### Updating dependencies

`hirsel update [ALIAS|ID[@VERSION]] [--plan] [--package-store DIR] [--libraries ROOT] [--json]`

Only `update` writes selections; `remove` only drops unreached ones. Use the same workspace
transaction as `add`.

1. **Re-read the named rows.** With no argument, every published row of the workspace; with
   an alias, that row of the nearest member (or of the workspace table); with an identity,
   every row that binds it. A git row re-resolves its `ref` (GIT-11), or with no `ref` is read at its
   `rev` unless the store holds that commit's record for the bound root, and a URL or archive row
   reads its bytes again. A registry row obtains witnessed candidates and complete status
   under the [registry selection rules](registry.md#5-client-selection-and-transport). A row whose source now yields another root is rebound to it and its
   `rev` with it. A row with `root` alone has nothing to re-read. Each new bundle is captured
   and verified as `add`'s step 4.
   If only a transitive dependency matches the identity, refuse without writing.
   Name the direct dependency that brings it in and print the `hirsel update`
   command for that binding. An unknown identity still reports no match.
2. **Select.** For every identity whose edges in the new closure do not all accept one root
   (section 5), the candidates are the roots those edges name plus eligible verified releases for registry rows, members aside. The selected root
   is the candidate of highest version that every edge accepts; for major 0 it stays within the
   least minor any floor names, unless `ID@VERSION` names another version exactly. `ID@VERSION`
   selects the candidate of that version, and is refused when no eligible candidate has that version. An exact version bypasses only the [registry selection age policy](registry.md#5-client-selection-and-transport).
   A retired pin with a sole otherwise eligible young fix refuses and prints its exact upgrade command. No candidate
   accepted by every edge is the `diamond` refusal, naming the exact edges whose binders must
   be republished. When a retained exact edge blocks a registry candidate in selection, the
   command names the candidate, the binder, and the pinned root. An identity a member provides
   is never selected: the member is its root. Registry candidates obey MIN-7 on direct
   and transitive updates; a newer compatible release may be held by the minimum.
3. **Write selections.** A row of `selections` is written for each identity whose selected
   root differs from what some edge records, with the selected root and a source that holds it;
   rows no edge needs any more are removed. A selection row never names a member.
4. **Check before writing.** The edited manifests are resolved and checked on an overlay
   exactly as `hirsel check` checks the workspace, dependency authority included. A refusal
   leaves every manifest and the lock untouched.
   One failure does not refuse. When a published library whose root and whole closure the edit
   leaves as they were locked fails to compile by itself, the edit did not cause it, and each
   such library must be replaceable one at a time. The command names it on standard error with
   its diagnostic, checks every other library that does not reach it, and does not check the
   packages that do. `add` applies the same rule.
5. **Report, then commit.** For each package whose effective root changed, it prints the
   identity, the old and new version and root, and the per-export authority diff (section 11);
   for each package now built against a dependency other than the one its publisher tested,
   one line such as `acme.dev/reader@1: published against acme.dev/json 1.4.0, built with
   1.4.2`. `--plan` stops here. Otherwise the manifests and then the lock are committed.

`update` never edits an `authority` list, never adds or removes a dependency row, and never
crosses a major: a new major is a new identity, which `add` binds. `--locked` and `--frozen`
refuse; under `--offline` update can read a local archive (§8). Update uses the same operator receipt and exit codes as add.

### Editable releases and retained checks

A consumer can take a complete local release of a single package as editable
source. [Source review](cli-tools.md#reviewing-an-editable-release) is opt-in. The
ordinary resolver, authority ceilings, publication rules, archive encoding and
command above still apply to ordinary workspaces.

The owner keeps three independent inputs in a private directory.

* `source/` contains the working app or library. Its local changes are all
  differences from `base/`, including untracked files, executable bits,
  deletions, configuration, generated inputs and assets. A rename can appear as a removal
  and an addition. A passing test implies no file coverage.
* `base/` holds the exact previous supplier bytes. The local
  `.hirsel-origin.json` records their tree digest, selected directory, identity,
  version and manifest. A moved tag or Git ancestor cannot replace those bytes.
  A missing or mismatched base prevents retirement. Each accepted revision
  records the incoming release here, including when a merge produced its source.
* `consumer/` holds an independent ordinary package with its own tests,
  helpers, fixtures and optional observations. The owner reserves the dependency
  alias `subject` with an empty authority ceiling. The package editor binds it
  to the source member. A distributor supplies only its ordinary release to
  the next consumer under an authorized identity. Private inputs, proposals
  and the base stay outside that release.

For each selected complete release, resolve it independently of the active
member. A return to a scoped stock package eligible for the current encoding
binds its checked content through an ordinary exact `Published` archive and
removes the editable member from the active graph. The consumer and its tests
stay in the new workspace, so later releases still have to pass them. A local app or source
release below the archive encoding minimum stays a source member. Never
raise the declared minimum to manufacture an archive. Recompute the production
and test graphs, check the workspace and execute the owner's tests on each
candidate. An incoming test is never evidence for a consumer requirement.

A proposal compares incoming stock first, previous supplier, local version and
the three-way carry. It may also try dropping a changed file, applying checked
source fixes or testing an independently edited draft. Identical inputs can
share one trial. Search may end before all alternatives have been checked.
Record failing checks, unavailable observations and remaining choices even
when some draft passed. Require a nonempty, fully executed passing owner
suite on the exact selected tree. Retirements, including replacements and
edits now identical upstream, require explicit approval of the combined diff.

A function can also ship an optimized body. `.hirsel-origin.json` then records the file, the
function, its reference body and its optimized body. The owner's behavior is the source with
every reference body in place. Merge, account for and select that behavior first. Then attach
each optimized body whose function still returns the same value as the merged reference for
every input, and test the resulting bytes. A body that no longer matches, was edited, or has
become the reference is not attached. It stays in the review with its cause and needs the same
explicit approval as a retired edit. Never record it as an ordinary edit instead.

The comparison is decided for a closed fragment and refused elsewhere: one unsigned word in and
the same type out, computed by `&`, `|` and `^` with constants. No operator there moves a bit
or can fail, so the results for all zeros and all ones are the complete truth table. A passing
test is never evidence for it. An optimization review allows no change outside function
bodies, and its candidate must give the same observations as the owner's version. A recorded
body or a saved verdict is only a claim, so each trial and acceptance compares again. The
shipped body is ordinary source with its own revision
([PROG-9](programs.md#prog-9-code-descriptors)). The compiler never takes the comparison as
leave to replace one body with another (R28).

An owner can also keep machine code for a function of the program in `consumer/`. `selections/`
then has one [selection](cli.md#selected-assembly) for each function, and `.hirsel-origin.json` has
the digest of each file. The source stays the behavior, so a selection never takes part in a
merge or in the choice between answers. Each trial builds the program from its candidate and proves
every selection for the function that the candidate has. Record the selection for that function
when the proof holds. When it is refused or can't be decided, or when no build ran, leave it out
and give its cause, with the same explicit approval as a retired edit. A comparison of two source
bodies is never evidence for machine code, and a selection is never evidence for source. An
acceptance proves its selections again. A build uses one only when `--selection` names it.

Use the same concrete observations on each version. The local preservation
policy proposes the changed answer when only one side changed. If both sides
changed differently and multiple passing answers remain, present a choice.
Missing or unstable observations are unknown. Choosing a revision never saves
an expectation. Only the owner can edit the consumer suite. Recheck the
competing outcomes and the final candidate after such an edit.

Acceptance binds the checked source, actual resolutions, compiler, observer,
working tree, supplier and expected Git state. Refuse stale inputs. Publish
the source, lock, bindings, immediate supplier and retained checks together
in a new directory or a private Git proposal commit. A plain resolver update
cannot bypass review, even when the working source equals its supplier. No
acceptance publishes a package, grants authority or activates a service.

An ordinary `hirsel update` inside such a workspace is refused, because it
would change bindings without running the retained checks. Any customization
flag selects this workflow, and a malformed request is refused before the
command reads or writes the caller's package.

### Removing dependencies

`hirsel remove ALIAS [--test] [--plan] [--offline] [--package-store DIR] [--libraries ROOT] [--json]`

With `--test`, remove looks up the alias only in `tests.dependencies`, keeps
production selections and updates only `hirsel.test.lock` alongside the manifest.
After the last test dependency is removed, that file records the remaining
graph and subsequent checks use `hirsel.lock` (§8).

For a production dependency, removal follows these steps.

1. **Find the row.** `ALIAS` names a row of the current package's `dependencies`, in its own
   manifest or in the workspace root's `root_package`. Any other alias is refused, naming it,
   and nothing is written. A workspace's shared `dependencies` table is edited by hand.
2. **Drop it.** The row is removed from the manifest with every other byte kept. Each
   `selections` row that no remaining edge reaches is removed with it; a selection a
   remaining edge still reaches is kept, so no other root changes.
3. **Check before writing.** The edited manifests are resolved and checked on an overlay as
   `update`'s step 4 does. The lock is derived from that resolution, so it loses the removed
   row and every row only that row reached, and keeps each row another edge still reaches.
4. **Report, then commit.** It prints the removed binding, then one `dropped` line per lock
   row it loses. `--plan` stops here. Otherwise the manifests and the lock are committed in
   `add`'s workspace transaction: a failed write leaves both files as they were.

Remove uses the same operator receipt and exit codes as add.

### Auditing dependencies

`hirsel audit [DIR] [--release] [--libraries ROOT] [--json]` resolves the workspace as `check` does
and prints, for every package reached without following toolchain bindings, its identity,
version, root and source; the row that binds it and that row's `authority`; every edge whose
recorded root differs from the effective one, as `tested` in the lock shows it (section 8);
and its card (section 11). For registry sources, verify release inclusion and replay status
through the witnessed head, including transitively bound roots. Report retirements,
reinstatements, takedowns and OSV advisories as [registry §5](registry.md#5-client-selection-and-transport)
specifies. Audit writes no manifest or lock.
Each checked member includes its own tests and the bindings under `tests.dependencies`.
When a member is linked as a dependency, only its production bindings are followed.
With `--release`, audit checks only production sources and bindings and uses `hirsel.lock`.
A package whose reached kinds exceed a row's list is reported in its card and makes the exit
status 2, so `audit` and `check` refuse the same workspaces.

With `--json`, a card has `carried`, `reached` and `verdict`, and a `witness` object that maps
each kind the package reaches to its witness path. Each export under `reached` has a `witness`
object of the same form for the kinds that export reaches.

`hirsel audit [DIR] --since REV [--release] [--libraries ROOT] [--json]` compares the workspace's own packages, not their
dependencies, with themselves at the Git revision REV. It resolves and checks the working tree,
extracts REV's tree to a temporary directory without touching the checkout, resolves and checks
the same package directory there with the same package store and input mode. If the library
root is in the repository, the comparison uses its copy at REV, and is refused when the workspace
binds a toolchain package that copy holds. The audit prints the
per-export diff (section 11) of every member package whose card differs: the kinds each export
newly reaches, each with its witness path, the kinds it no longer reaches, the changes in
carried authority, changes to public `noalloc` promises, and a changed verdict.
Removing `noalloc` from a public function breaks callers that require the promise.
Adding it is compatible. A member's reach follows its calls into its
dependencies, so a dependency that changed between the two revisions shows in the member's
diff. A member absent on one side counts as a package with no exports there. With `--json` the
output is `{"since": REV, "packages": [{"id", "diff"}]}`, where `diff` has `before`, `after`
and `exports`, and each export has `change`, `reached`, `witness`, `takes`, `returns`,
`provided`, `wasm` and `unresolved`. A changed public function promise adds
`noalloc` with `before`, `after` and `breaking` Boolean fields.
The `reached`, `takes`, `returns`, `provided` and `wasm` fields are
`{"added", "removed"}` lists and `witness` maps each added reached kind to its path. This
mode reads no registry status and writes no manifest. The exit status is 2 when some export
reaches a kind it did not reach at REV, loses a public `noalloc` promise, when a member's reach is unresolved, or when a row's
list is exceeded in the working tree; otherwise it is 0. A REV that Git cannot resolve to a
tree, or that does not check, refuses the command.

## 13. Verification

The [fixture oracles](package-verification.md)
give the input bytes and expected results. Each law links to its fixture owner.

| Law | Rule | Fixture |
|---|---|---|
| L1 | §5 | Diamond refusal, equal roots and distinct majors |
| L1b | §5 | Floor selection and version collisions |
| L2 | §8 | Stale locks, including transitive changes |
| L3 | §8 | Absent and damaged content under locked and offline modes |
| L4 | §1 | Member source link containment |
| L5 | §1 | Test-only files in a library module |
| L6 | §7 | Self-contained archive closure and atomic refusal |
| L7 | §10 | Rebinding, affected tests and recipe identity |
| L8 | §10 | Foreign metadata and warm link admission |
| L9 | §10 | A changed site under an equal code address |
| L10 | §8 | Lock obligation for a coalesced member |
| L11 | §5 | Identity validation on every incoming edge |
| L12 | §1 | Member directory boundary throughout the walk |
| L13 | §5 | Image admission for the resolved closure |
| L14 | §10 | File renames in images, sites and recipes |
| L15 (L6.1) | §12 | Workspace state after refused add |
| L16 (L6.2) | §12 | Independent head root witness |
| L17 (L6.3) | §8 | Warm and cold use of the committed binding |
| L18 (L6.4) | §12 | Changed bytes at a bound source |
| L19 (L6.5) | [HDATA editing](hdata.md#editing) | Comment-keeping manifest insertion in `fmt --data` layout |
| L20 (L6.6) | §12 | Single source capture, including a renamed head |
| L21 (L6.7) | §7 | Bounded admission and partial cache write |
| L22 (L6.8) | §12 | Concurrent edits and repair after rename |
| L23 (L7.1) | GIT-10 | GitHub reference and default branch selection |
| L24 (L7.2) | §11, §12 | Source grammar, the listed SOURCE forms and ambiguous references |
| L25 (L8.1) | §4 | Shared workspace binding |
| L26 (L8.2) | [HDATA locators](hdata.md#dependency-bindings) | Archive path relative to its declaration |
| L27 (L8.3) | §4 | Virtual-root declaration without an edge |
| L28 (L8.4) | §12 | Interrupted two-manifest add and retry |
| L29 (S9) | §12 | Fetch-free toolchain and member forms |
| L30 | GIT-2, GIT-6 | Reached siblings and nested sources |
| L31 | GIT-6, GIT-9 | Pack verification and nested admission |
| L32 | GIT-3 | Tree component lookup and link boundaries |
| L33 | GIT-4 | Repository code, filters and host configuration |
| L34 | GIT-7, GIT-12 | Locked fetch, carrier refill and offline builds |
| L35 | GIT-11, §5 | Moved references and named updates |
| L36 | GIT-5 | Submodules and LFS pointer bytes |
| L37 | GIT-6, GIT-7 | Pack, response and nested fetch bounds |
| L38 | §1 | Scoped package identity across aliases |
| L39 | §5 | Major-zero floors and rechecking consumers |
| L40 | §6 | Packing a checked, publishable member |
| L41 | §11 | Per-binding authority and witness paths |
| L42 | §8 | Frozen network and DNS isolation |
| L43 | §7 | Fresh checkout checks offline across a displaced floor |
| L44 | §7 | Exported store contains exactly the effective workspace roots |
| L45 | §10 | A second workspace selecting the same roots checks no dependency body |
| L46 | §10 | A displaced child rechecks its consumers and every package above them, and nothing else |
| L47 | §10 | Composed and source checks agree on diagnostics, sites, descriptors, authority and R |
| L48 | §10 | A name outside a package's bindings never changes its image |
| L49 | §10 | Equal image bytes for one key on Linux x86-64, Linux arm64 and macOS arm64 |
| L50 | §10, [CLI](cli.md#remote-cache) | Received images: purpose trust, contributors and withdrawal |
| L51 | §7 | A closure archive restores a store that checks offline, under the specified key |
| L52 | §7 | A damaged, over-bound, unpinned or foreign-lock closure archive installs nothing |
| L53 | §7 | A workspace with no lock reports a cache skip |
| L54 | §7, GIT-12 | Warm and cold stores agree after a rev change |
| L56 | §10 | A changed toolchain opens no image an earlier toolchain wrote |
| L57 | §5 | A vendored copy that does not hash to its pin is refused, naming the root |
| L58 | §5 | A manifest naming std@1, which binds a published package, is refused |
| L59 | §5 | A toolchain package binding a pinned published package checks frozen with an empty store |
| L60 | §5 | A published library's toolchain edge resolves to the member supplied by the library root |
| L61 | §5 | A library bound to that member is checked against the member's edited source |
| L62 | §5 | An untrusted member cannot satisfy a published library's toolchain edge |
| L63 | GIT-1, GIT-2, §12 | A commit in a local repository is added, tested and refilled on a cold store |
| L64 | §7, §12 | An archive outside the workspace is put in the store and bound to it |
| L65 | §6 | Publish refuses a closure bound to a `file://` repository |
| L66 | §5 | Update under the library root rebinds only its package and keeps the toolchain member's binding; without the root it refuses the clash naming both |
| L67 | §5, GIT-12 | A vendored root answers a Git binding only for its recorded commit: an edited rev is fetched and refused, or refused offline |
| PKG-UX-1 | §12 | Member reachability, shortest paths and introducing edges |


Multi-member development, packaging, sites, and hosted releases are authored in `app.hirsel` ([APP-1](app.md#app-1-one-value-in-ordinary-hirsel), [APP-8](app.md#app-8-hosted-release-and-durable-identity)). A single standalone Place requires no `app.hirsel`.
