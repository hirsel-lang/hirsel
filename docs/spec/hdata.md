# HDATA

HDATA is Hirsel's typed configuration format. A `.hdata` file is a UTF-8 document
with one qualified record constructor, written `module.Root(field: value, ...)`.
The reader matches the root against the schemas the caller accepts. The reader
uses the schema to interpret values and does not evaluate code. [Data parser][data-parser]
and [reader][data-reader].

## Syntax

HDATA uses Hirsel's [source text and comments](syntax.md#lang-1-source-text) and
[literal spelling](syntax.md#lang-3-literals). Commas separate fields and elements.
Line breaks are whitespace inside parentheses and brackets. A trailing comma is
allowed. Each record field uses `name: value`, in any order.
Nested records use unqualified constructors such as `Build(root_limit: Some(1048576))`.
A variant with named fields uses the same field syntax. A positional variant uses
arguments in schema order, as in `Dir("data")`. A variant without fields is a bare
name, as in `ChargeV1`. [Data parser][data-parser] and [reader][data-reader].

| Schema type | HDATA form |
|---|---|
| Scalars | Booleans, characters, strings, bytes and numeric literals of the expected type. The reader checks numeric range and refuses non-finite floats. |
| Unit and tuples | `()` for unit and comma-separated elements in parentheses for a tuple. A single parenthesized value without a comma groups a value. |
| `List[T]` | `[value, ...]`, in list order. |
| `Map[String, T]` | `[("key", value), ...]`, with unique decoded string keys. |
| `Option[T]` | `Some(value)` or `None`. Omitting an optional field means `None`. |
| Record | `Record(field: value, ...)`. Supply every field that has neither an option type nor a schema default. |

The scalar types are `bool`, `char`, `String`, `Bytes`, `u8`, `u16`, `u32`,
`u64`, `i8`, `i16`, `i32`, `i64`, `f16`, `bf16`, `f8e4m3`, `f8e5m2`, `f32` and `f64`. An unsuffixed number
takes the schema's numeric type of the same literal kind. A suffix must match
that type. A byte literal such as `b'a'` supplies a `u8`. [Scalar reader][scalar-reader].

A document is refused for invalid UTF-8 or syntax, additional top-level input,
an unaccepted root, unknown or duplicate fields, a missing required field,
a duplicate map key, or a value of the wrong type, constructor or arity.
The reader also refuses when a decoding limit is exceeded. Limits cover input
bytes, syntax nodes, nesting, collection length, decoded bytes, key comparisons,
and diagnostics. A rejected document returns a bounded report. Issues carry schema paths and byte origins. Duplicate keys identify both spellings. An omitted field points to the enclosing record's closing delimiter. [UTF-8 and parser checks][input], [reader][data-reader], and [limits and diagnostics][data-limits].

## HDATA-VALIDATE-1: Witnessed document validation

A structural nominal declaration may attach one `@validate(function)` in its
declaring module. The witness binds the concrete type, its document alias,
descriptor and the closed specialization of that function and its helpers.
The function reads the constructed value, borrows a scoped `data.Check[T]`
issue sink and returns unit. A hook can neither replace the candidate nor
retain its occurrence handles. A change to reachable code or constants, the
report ABI or the cost schedule changes the validation artifact's identity.

**Attachment.** The hook has type `fn(value: T, mut check: data.Check[T]) nowait`, where `T` is the annotated declaration: a transparent,
non-generic `type`. A second `@validate` on one declaration is a duplicate
attribute (LANG-7). `data.Check[T]` and `data.Place[T]` are opaque scoped types of
`std.data`, so a program can neither construct a sink nor keep a place past the
invocation that resolved it (PROG-2, OWN-19, OWN-20).

**Selectors.** `data.path(value, selector)` and `data.path_at(value, selector,
ordinal)` take the value under validation and a literal selector the compiler
checks against `T`. The `data.Place[T]` they return borrows the value, which
leaves the sink free for `data.issue(mut check, ..)`, and files issues only in
a `data.Check[T]`. A selector
is dot-separated steps from the hook's occurrence: a field name, a case name
followed by a payload field name or slot, a tuple slot, or `[]` for the list
element or map entry value at the supplied ordinal. An option is entered
without a step. The empty selector names the occurrence. `path` takes a
selector with no `[]` step and `path_at` one with exactly one.

**Closed call graph.** The compiler admits the hook's whole call graph when it
checks the declaration. The graph is the hook and every function a member calls
or names as a value: a function or closure reference, or a `code.describe`
descriptor. It refuses a hook whose graph reaches a closed-list function
(LANG-20) other than `code.revision`, a function with no body here, a host
operation, a granted authority, a wait or task channel, `isolate`, a `bound`
scope or a pack export. `code.revision` is admitted: the hook's code is
assembled without revisions (PROG-9), so a read returns `None` for every
revision root except a core function the compiler implements, whose revision
it returns. The value depends only on the hook's code address, which the
artifact identity covers. A call
through a function value is admitted, because nothing outside the graph can
produce one. A function value is made only by a reference in a member's body,
no static holds one (LANG-20 refuses a computed constant whose type holds a
`fn` or `StaticFn`), and the hook's input is data: a hooked type that holds a
function value is refused at its `@validate`. The refusal names the offending
function and the calls and references that reach it.

**Artifact.** The validation artifact identity is a hash of the report ABI
version, the cost schedule version, the type's path and the hook's code address
(PROG-10), which covers every function and constant the hook reaches. The
schema source map lists the byte range of the declaration, its rule, its hook
and each field. It has its own version and digest and is no part of the
artifact identity, so a comment or a moved declaration changes only the map.
The witness of a hooked type binds each hook its descriptor declares, in
descriptor order, by those artifact identities and rule sites. In a native
program, static `std.data.witness` compilation compiles reachable hooks
natively through the same backend. A recipe carries the closed core rule image
in the witness instead, and one whose entry reaches a decode of a hooked type
also carries the canonical evaluator that runs it. Dynamic or untrusted rule
images and host readers independently admit and run the closed core rule image
on the canonical evaluator. Every path preserves identical observable
semantics: rule identity, the precise Price Schedule 1 step, byte and
activation accounting, bounded host stack, typed faults, cleanup, source spans
and issue order. A built-in
hooked root ships its witness and rule image with the toolchain, beside the
SHA-256 of the joined schema source it was built from; the build refuses a
missing, stale or orphaned pair and runs no generator. A host reader refuses a
hooked descriptor that carries no rule image, or in a process with no engine.

**Admission.** Parse one document through EOF and check the whole root's
structure. After a bad slot, continue only at a known sibling boundary.
A present malformed field receives its own error once. Fatal syntax, a wrong
root, a structural error or a hard refusal prevents all hooks. On a valid
root, visit each concrete occurrence once, children before parent. Visit record
fields in declaration order, tuple and active sum payloads in slot order, the
present payload of an option, and list elements and map entries in document
order. Equal values at different locations have separate occurrences. Execute
each hook's emissions in program order. Publish the ordinary `T` only after
the last applicable check succeeds. A later mutation or a separate constructor
has its ordinary language semantics.

**Result.** The validation ABI is `Result[T, data.Report]`. A report has
`outcome`, an ordered list of `issues`, and `truncated: bool`. The outcomes are
`Invalid`, `Limit(kind)` and `ValidatorFault(ruleSite)`. Each issue contains a
schema-owned code, a safe message, a schema path, a primary origin and an
optional related origin with its role. A document site identifies the input
revision and half-open UTF-8 byte offsets. Field names in a path come from
the schema. A numeric occurrence ordinal can distinguish equal elements.
Map keys, excerpts, secret handles and other input text stay private. A rule
site identifies the declaration or instruction in the matching schema source
map. A fault such as arithmetic failure, a failed assertion or selecting an
out-of-range occurrence ends validation at that site. A rule rejects data
by emitting an issue.

**Origins.** Distinguish a written field label, its value, a map key and its
value, and each list or payload slot. For a duplicate key, blame the later
written key and relate the first, even when their escapes differ. An explicit
`None` has its own written value span. An implicit `None` has origin
`Omitted`. An absent field filled by a schema default has origin
`DeclaredDefault`, even if a written value could have the same bits. Anchor
either missing occurrence at the start of the nearest written record's closing
delimiter, with a zero-length span. A default may also refer to its schema site.
Prefer the written operand as primary when a rule relates it to a default.

**Ordering and completeness.** At a record, emit unknown labels in lexical key
order, with source order for ties. Establish that order before applying the
output cap, charging comparisons even for a late key. Then check declared
fields in declaration order, including missing fields at their declared slot
and duplicate occurrences in source order. Process other collections in
occurrence order. Retain issues lazily, up to the document-wide diagnostic cap
K. Completing with exactly K issues yields `Invalid` with `truncated=false`.
Observing issue K+1 ends validation through an uncatchable stop and yields
`Invalid` with the first K issues and `truncated=true`. At K=0 a valid root
succeeds. Its first issue yields `Limit(diagnostics)`, an empty list and
`truncated=true`. A hard work or storage refusal before overflow preserves
the retained prefix and reports its own `Limit(kind)`. The outcome records
incompleteness even when no issue was dropped.

**Settings.** A document hook may check a relation whose supplied operands
already determine the answer. The owner checks the effective values after it
selects the active Place and merges the file, CLI, template, designated values
and defaults. For example, a file specifying only an upload frame size leaves
the frame-versus-total check to the resolver when a CLI assignment may supply
the total. A resolution report identifies each winning source and its role.
The activation owner checks authority, funds and clock-dependent calculations
before opening resources. A semantic setting in an inactive Place cannot
refuse activation of the selected Place. [Settings binding](settings.md)

**Resource boundary.** All hooks on the document share `validation_steps`,
`validation_bytes` and a bounded activation stack. With sufficient enclosing
resources, the same witness, bytes and limits give the same report on every
consumer. Account for argument transfer, occurrence lookup, comparisons,
stack frames, scratch and retained output before performing the work or
allocating storage. Charge variable-width operations for their input or
output length. Native addresses, platform word sizes, randomized hash
iteration and wall time cannot enter the logical charge. A witness with no
rules needs no validation executor when the caller requests no origins.

**Price schedule 1.** The validation artifact records the schedule version.
A change to any price or rule below changes that version.

*Steps.* Entering a block charges one step for its terminator. Each
instruction, a constant included, charges one step before it runs. Entering
an activation enters its first block. Charge one additional step per byte
transferred across the invocation boundary, and one per unit of a
variable-width operation's work row (docs/spec/budgets.md, "Work steps")
instead of that row's quantum and weight: a byte comparison's units are the
bytes of both operands, a copy's the bytes copied. Charge each operation's
units before its work. Scalar operations have fixed width. Zero steps cannot
enter a hook.

*Bytes.* Count sizes in octets. `validation_bytes` bounds the sum of the
four live quantities below at every point of the invocation.

| Quantity | Price | Reserved | Released |
|---|---|---|---|
| Argument image | Its canonical size. | Before the transfer copies its first byte. | When the invocation ends. |
| Activation | `64 + 8 × values + 16 × addresses + slots` for the entered function. | When the entry is admitted, before the frame is built. | When the activation returns or fails, or when the invocation stops. |
| Cleanup workspace | `32` per pending traversal item of a drop. | Before the item is recorded. A drop keeps its high-water reservation. | When that drop finishes, or when the invocation stops. |
| Hook storage | The logical bytes of each allocation. | Before the allocation. | When the storage is freed, or when the invocation ends. |

In the activation price, `values` counts the SSA values of the function's
closed IR body: parameters, block parameters, constants and results.
`addresses` counts its declared addresses. `slots` sums its declared slots'
sizes in the fixed logical layout. The price covers the frame's registers,
slots, return continuation and call scratch. It depends on neither the
arguments nor the target. In the canonical argument image a list or map has
an eight-byte count. Store each list element or map pair in visitation order.
A map key, string or `Bytes` value has an eight-byte length followed by its
bytes. A record, tuple or case payload stores its fields or slots in schema
order with no padding. A sum or option has an eight-byte case index before its
active payload. Unit takes no bytes. `bool`, `u8`, `i8`, `f8e4m3` and `f8e5m2` take one byte,
16-bit integers, `bf16` and `f16` two, 32-bit integers, `char` and `f32` four, and other scalars
eight, in little-endian order, even on a 32-bit caller.
The executor keeps suspended activations in this priced workspace and runs
on its caller's thread. It reserves no host stack of its own, and its host
stack use does not grow with the activation count.

*Activations.* A document's hooks may have at most 64 live activations,
including the root. A call may enter fewer when its step or byte allowance
runs out first.

For example, a closed rule image written by hand sums a two-element
`List[u64]` and the values of a two-entry `Map[String, u64]` with one-byte
keys, then calls a comparison helper. The argument image takes
`8 + 8 + 2 × 8 + 2 × (8 + 1 + 8) = 66` bytes and 66 transfer steps. The rule body has 28 values and 5 addresses, so its
activation costs `64 + 224 + 80 = 368`. The helper has 4 values, 1 address
and one eight-byte slot, so it costs `64 + 32 + 16 + 8 = 120`. Both are live
during the call. The invocation needs exactly `66 + 368 + 120 = 554` bytes
and 2 activations. The rule charges 60 steps for its instructions and block
terminators and the helper charges 7. The invocation needs exactly
`66 + 67 = 133` steps. One fewer of any of the three refuses.

That image's entry takes no parameter and returns a `bool`. A `@validate` hook's
entry also takes a `Check` and returns nothing. The same body as a hook holds
one more value, so it needs 562 bytes and still 133 steps. The schedule prices the
closed IR and not the source text. A hook compiled from source with the same
meaning has its own instructions, values and addresses, and so its own price.
Native code and the interpreter charge that same price.

**Stops.** An operation can need several admissions. The transfer needs
steps and bytes. An activation entry needs the step for its first block's
terminator, the activation's bytes and one activation. An allocation needs
bytes. Apply the enclosing task's ordinary step and capacity rules first.
Validator-local stops then take precedence in the order steps, bytes,
activations, followed by executing the operation, including an issue emission
or a fault. A refused operation has no partial effects and keeps no
reservation. Preserve a previously observed terminal outcome. Return unused
outer reservations and discard unpublished values and scratch on every exit.
A stop is a typed result on every target. It never unwinds or ends the
process, and the same caller can validate again afterwards with its full
allowance. An outer task failure or host failure keeps its existing channel.
A validator-local resource stop returns `Limit(validation_steps)`,
`Limit(validation_bytes)` or `Limit(activations)`.

## Checking documents

`hirsel data check FILE` and the editor read a document through one check.
A fixed-role file (`hirsel.hdata`, `hirsel.lock`, `config.hdata`, `product.hdata`,
`toolchain-packages.hdata`, `workloads.hdata`) is read with its built-in roots.
Any other document is read with the built-in module its `alias.Type` head
names. A head never shadows a built-in module, and a package cannot register
a built-in module's alias.

Otherwise the enclosing workspace names the schema. Each member's `schemas`
maps a root to a public function of no arguments whose whole body is
`data.witness("alias")` and whose result is `data.Witness[Type]` for that
root's alias and type. The check reads this declaration without running it.
It builds the witness from the member checked against the frozen lock, with
the editor's unsaved sources when in the editor.
`--schema module.function` binds the root to a function of the document's
own package, and `--package NAME` selects among the members that register
it. Both tools read with the same limits, with `diagnostics` raised to
`collection`.

| Exit | Verdict | Meaning |
|---|---|---|
| 0 | `valid` | The document decodes and every rule accepts it. |
| 1 | `invalid` | A structural or rule issue. |
| 3 | `incomplete` | A limit, validator fault, host memory or capacity stop. |
| 4 | `unresolved` | `data.root.unknown`, `.ambiguous`, `.inaccessible`, `.mismatched` or `.no_workspace`. |
| 5 | `unavailable` | The schema package does not check, or its lock or resolution fails. |

`--json` writes a [v2 envelope](cli.md#machine-output). `result` contains the
verdict, the schema binding, and any issues with their paths, site roles, and
spans. Read canonical diagnostics from top-level `diagnostics`. The editor
shows the same issues with their related
sites, a fault's rule in the schema file, hover from the schema's `///`
documentation and definition on fields, cases, types and the document head.
A document never keeps a previous version's verdict: a schema that cannot
be read gives `data.unavailable`.

## Editing

A command that changes an existing dependency binding preserves the bytes outside the
edited values. When `hirsel add` writes a new dependency or `hirsel update` changes the
root's selections, the edited file uses the `hirsel fmt --data` layout and keeps every
comment. A new map entry goes in sorted position if the existing map is sorted and at
the end otherwise. [Data editor][data-editor].

## Project and workspace manifests

The file name is `hirsel.hdata`. The project loader accepts `pkg_v1.Package` and
`pkg_v1.Workspace`. A workspace can include a package at its root via
`root_package: Some(Package(...))`. Each other member has its own
`hirsel.hdata` with a `pkg_v1.Package` root. See [workspace discovery](packages.md#3-finding-the-workspace)
for which file a command reads. [Accepted roots][project-roots] and [project schema][pkg-schema].

```hdata
pkg_v1.Package(
    name: "local/app",
    version: "1.0.0",
    min_hirsel: "0.5.0",
    sources: [("main.hirsel", "main")],
    dependencies: [],
)
```

```hdata
pkg_v1.Workspace(
    members: ["app"],
)
```

### Package fields

The [`Package` schema][pkg-schema] declares the following fields.
First-party libraries outside the toolchain inventory use the `hirsel.ai/` scope.

| Field | Type | Meaning |
|---|---|---|
| `name` | `String` | [Package name](packages.md#1-canonical-library-content). Bare names are reserved for toolchain packages. |
| `version` | `String` | The [version](packages.md#1-canonical-library-content) supplies the major. |
| `min_hirsel` | `String` | The [minimum Hirsel](packages.md#minimum-hirsel) the package needs, as `MAJOR.MINOR.PATCH` with no suffix. Required for a scoped or local name and refused on a toolchain package. It enters canonical library content. |
| `description` | `Option[String]` | The registry release's one-line summary. The loader refuses blank strings and control characters. Omission publishes an empty description. This field is outside canonical library content. |
| `license` | `Option[String]` | The package's [declared license](packages.md#declared-license) as opaque UTF-8 text. Omission or `None` means unknown. This field is outside canonical library content. |
| `topics` | `Option[List[String]]` | Up to five discovery topics, each a lowercase ASCII slug matching `[a-z][a-z0-9-]{1,23}`. This field is outside canonical library content. |
| `stated_loops` | `Option[bool]` | With `Some(true)`, refuses a `loop` or `while` without `limit` or `forever` in this package's sources and `tests.sources` ([LANG-16](language.md#lang-16-loops)). It never applies to a dependency. This field is outside canonical library content. |
| `comptime` | `Option[Comptime]` | Bounds on evaluating this package's computed constants and assertions (`steps`, `bytes`, `activations`, `package_steps`). |
| `charge` | `Charge` | Optional. Selects the [charge policy](programs.md#prog-1-packages); defaults to `ChargeV1` when omitted. |
| `sources` | `Map[String, String]` | Package-relative source file paths or glob/exclude patterns (`*`, `**`, `?`, `!exclude`) mapped to module paths (`""` derives the module path from standard `src/` layout). Glob traversal honors `.gitignore`, skips hidden dot-entries, and resolves deterministically in bytewise path order without pinning local files in `hirsel.lock`. Several files may share one module when mapped explicitly. At least one source is required. Published content uses the concrete expanded source inventory. The [path, glob, and file rules](packages.md#1-canonical-library-content) apply. |
| `assets` | `Option[List[String]]` | Literal package-relative companion files covered by the package root; exported explicitly via `hirsel assets export`. |
| `dependencies` | `Map[String, Dependency]` | Source alias to [dependency binding](#dependency-bindings). Use `[]` when the package declares no bindings. |
| `program` | `Option[Program]` | [Entry, grants, and exports](#program). |
| `compute_exports` | `Option[List[String]]` | Dotted module and function names for [compute builds](cli.md#wasm-compute) when no `--entry` is supplied. The names select public functions in this package. A selected function is admitted by [the code it reaches](cli.md#compute-admission). Their order has no effect on the artifact. This list is outside canonical library content. |
| `compute_state` | `Option[String]` | Dotted module and type name of the [state type](cli.md#compute-export-roles) for stateful compute builds when no `--state` is supplied. The name selects one closed type in this package. The type may name handles compute lacks; [compute admission](cli.md#compute-admission) judges the code that makes it. Each selected export takes its role from where that type stands in its signature. With `None`, the artifact holds no state and every export is a call. Only [Wasm32 builds](cli.md#wasm-compute) hold state: a native compute library refuses a package that sets `compute_state`. This field is outside canonical library content. |
| `compute` | `Option[Compute]` | [Compute profile](#compute) for Wasm32 and native compute builds. |
| `schemas` | `Option[Map[String, String]]` | Document root `alias.Type` to the witness function `module.function` that builds its schema. See [checking documents](#checking-documents). |
| `provider_inputs` | `Option[Map[String, Input]]` | Opaque provider input types this package owns, by key. Declaring any requires package encoding 8. |
| `provider` | `Option[Provider]` | Host protocol version, phases, and resource classes provided by this package. Declaring it requires package encoding 8. |
| `provider_operations` | `Option[Map[String, Operation]]` | Typed provider imports bound to declarations in this package's modules, by key. Declaring any requires package encoding 8 and `provider`. |
| `build` | `Option[Build]` | [Build settings](#build-and-place). |
| `place` | `Option[Place]` | [Place settings](#build-and-place). |
| `tests` | `Option[Tests]` | [Test configuration](#tests). |
| `foreign` | `Option[Map[String, ForeignModule]]` | Module path to [foreign module configuration](#foreign-modules). |
| `selections` | `Option[Map[String, Selection]]` | [Published-root selections](#selections), allowed here only when this package is the workspace root. |
| `toolchain` | `Option[ToolchainPin]` | [Compiler selection](#project-toolchain) for a standalone package. It selects a compiler and is unrelated to `min_hirsel`, which states what the package needs. |

### Workspace fields

The [`Workspace` schema][pkg-schema] declares the following fields.

| Field | Type | Meaning |
|---|---|---|
| `members` | `List[String]` | Explicit member directories relative to the workspace. The root package belongs to the workspace through `root_package`. |
| `dependencies` | `Option[Map[String, Dependency]]` | Explicit bindings available to members through `Inherit`. |
| `root_package` | `Option[Package]` | The package in the root directory. Put its selections on the surrounding `Workspace`. |
| `selections` | `Option[Map[String, Selection]]` | [Published-root selections](#selections) for the workspace closure. |
| `toolchain` | `Option[ToolchainPin]` | [Compiler selection](#project-toolchain) for this workspace. |

The loader refuses a repeated member path, `.`, parent traversal, and other
invalid member paths. It also refuses a workspace that tries to inherit its own
dependency declarations. [Workspace membership and inheritance](packages.md#4-workspaces)
define the checks that need the surrounding manifests, including duplicate
identities and members claimed by a nearer workspace. [Manifest validation][manifest-loader].

Multi-member local development, sites, SDK outputs, working directories, and
service arguments are declared in [`app.hirsel`](app.md) rather than in
`pkg_v1.Workspace`.

### Dependency bindings

The [`Dependency` and `Capability` schemas][pkg-schema] define these cases.
The map key is the alias used in source. `core` is always bound and cannot be
declared. The alias must match `[a-z][a-z0-9_]*` and be at most 64 bytes.

| Case | Fields and meaning |
|---|---|
| `Toolchain` | `package: String` is the bundled package and must equal the alias. `major: u32` must match the installed major. `authority: List[Capability]` must be empty. The toolchain supplies `std` and the [bundled package inventory][inventory]. |
| `Path` | `package: String` and `major: u32` name the member identity. `path: String` names the member directory relative to the declaring manifest. `authority: List[Capability]` sets the consumer's ceiling. |
| `Published` | `package: String` must be scoped. `major: u32` is the expected major. `root: String` pins the content as `sha256:` followed by 64 lowercase hexadecimal digits. `locator: Locator` names the source. `authority: List[Capability]` sets the consumer's ceiling. In an in-tree package's manifest (a `core/programs` member or helper package) it is a [toolchain pin](packages.md#5-resolution), read from the toolchain's vendored copy. |
| `Inherit` | Takes the whole workspace binding for this alias. The workspace must supply a binding with that alias. |
| `Open` | Declares a driver package's one client slot, bound by the application that selects the driver via `Program.driver`. |

Each `authority` item is a bare capability kind. A duplicate kind is refused.
See [dependency authority](packages.md#11-dependency-authority) for the ceiling
check and [resolution](packages.md#5-resolution) for how bindings are resolved.
[Manifest validation][manifest-loader].

The [`Locator` schema][pkg-schema] defines the source for a published dependency
or selection. The content root pins what is loaded.
Only the root contributes to canonical library content. The locator tells
the resolver where it may obtain the content.

| Case | Meaning |
|---|---|
| `Store` | The binding supplies no fetch source. [Package resolution](packages.md#5-resolution) governs how the root is acquired. |
| `Archive(String)` | Slash-separated archive path relative to the declaring manifest. The loader resolves `..` lexically and refuses a path that leaves the workspace root. The lock records the resulting path relative to the workspace root. |
| `Url(String)` | HTTPS URL of a [package archive](packages.md#7-package-archives-fetching-and-the-store). |
| `Git` | `url: String` names the HTTPS repository, or `file://` and an absolute path for a repository on this machine, which has no `reference`. `rev: String` pins the full commit ID. `reference: Option[String]` may name the full branch or tag ref from which the commit was resolved. `dir: Option[String]` may name the package directory in that commit. [GIT-1](packages.md#git-sources) defines their validation. |
| `Registry(String)` | Canonical HTTPS registry origin. The loader checks the user's scope route before contacting the registry. [Registry trust](registry.md#5-client-selection-and-transport). |

### Selections

The [`Selection` schema][pkg-schema] has two required fields. `root: String`
pins the chosen published content in the same form as `Published.root`.
`locator: Locator` names its source. The map key is a scoped identity in
`name@major` form. See [workspace selections](packages.md#4-workspaces) for
where a selection may be declared and how it applies to the closure.

### Program

The [`Program` and `Export` schemas][pkg-schema] declare the following fields.

| Field | Type | Meaning |
|---|---|---|
| `sizing` | `Option[String]` | Package-local `module.function` for the pure Runner sizing check. |
| `module` | `Option[String]` | Module of the [entry function](programs.md#prog-3-entry). Defaults to `main`. |
| `function` | `Option[String]` | Entry function identifier. Defaults to `main`. An operation that needs an entry refuses a missing or invalid entry. |
| `grants` | `Option[List[Grant]]` | [Execution grants](#grants) for the selected package. `Some([])` explicitly supplies an empty list. |
| `settings` | `Option[Map[String, Setting]]` | [Hosts and ports](#program-settings) that a build or run gives. |
| `exports` | `Option[Map[String, Export]]` | Additional [recipe exports](launch.md#release-recipe-and-host-assembly). Each key is a nonempty export name other than `main`. |
| `driver` | `Option[Dependency]` | Driver package supplying this application's outer program (a `Path`, `Toolchain`, or `Published` binding with its authority ceiling; outside canonical library content). |
| `entry` | `Option[Entry]` | Driver entry choice (`Process`, `Hosted(key, produce)`, or `ExportsOnly`; defaults to `Process`). Only a package with an `Open` dependency declares it. |
| `protocol` | `Option[Protocol]` | Host protocol served by a driver (`provider`, `version`, and `references` mapping keys to `<open alias>.<function>`). Only a package with an `Open` dependency declares it. |

When the package omits `grants` or sets it to `None`, `hirsel check` checks the entry
signature and its reachable code against the capability kinds in that signature.
Build and run still require matching grants. With `Some`, even `Some([])`, the check
also matches the parameter kinds and directory count against the declared list.

A driver with an `Open` client needs the selecting application to supply its client
types and functions. Checking that driver on its own reports the unbound slot at
`Open`. A driver author can pack it with a closed example client. A package that lists such
a driver in `dependencies` is refused, with the driver and its client slot named.

Each `Export` requires `role: Role` and `function: String`. Its
`module: Option[String]` defaults to `main`. `Role` has four cases: `Replay`
names a public zero-parameter function returning `runner.ReplayEntry[G, H]`;
`Publish` names a non-waiting public function with no capability parameters whose
parameter and result types need a [PACK-15 adapter](packing.md#pack-15-the-typed-export-adapter);
`Public` names a published callable under the public-call restrictions; and `Host`
names a driver's private entry invoked only by the selected admitted host.
The program's own entry supplies the `main` export without an `exports` row. Declaring an export
grants it no authority. A dependency's program settings are unused. The exports
contribute to the release recipe identity but are outside canonical library
content.

### Build and Place

The [`Build` and `Place` schemas][pkg-schema] declare the following fields.
The launch setting links give the accepted ranges and defaults.

| Field | Type | Setting |
|---|---|---|
| `Build.root_limit` | `Option[u64]` | [Executable root allowance](../launch-settings.md#build-root-limit). |
| `Build.workers` | `Option[u32]` | [Worker count](tasks.md#conc-15-units), 1 to 1024. |
| `Build.compile_timeout` | `Option[CompileTimeout]` | [Compile budget](cli.md#time-limits) of each command. `CompileTimeout` takes optional `check`, `build` and `test` durations such as `"90s"`, or `"none"`. |
| `Place.n_place` | `Option[u64]` | [Place registration allowance](../launch-settings.md#place-n-place). |

Build, run and dev use the selected package's `Build.root_limit` when set, with or without a `program` entry.
In build and run, `--set build.root_limit=BYTES` replaces the manifest's value for that command. The compiler accepts an omitted allowance in both profiles.
Assembly from `--recipe` reads the allowance from the recipe.

`Build.workers` is the only source of a standalone executable's worker count.
The CLI can supply `--set build.workers=N` when the manifest omits it, and supplying both is refused.
A value outside 1 to 1024 is refused and never clamped.
The count is absent from the executable's identity, the recipe and every pass key, so two builds that differ only in it share their compiled content.
Recipe emission and embedded-image builds ignore the manifest's worker count and refuse an explicit `--set build.workers=N`. A Place uses its host's worker settings.

### Compute

The [`Compute` schema][pkg-schema] declares the memory profile of the selected
package's [Wasm32 compute builds](cli.md#wasm-compute) and experimental
[native compute libraries](sdk.md#native-compute-library), which share the same
verified selection and arena layout. Every compute build reads the profile from
the package; the CLI has no option for it. The schema gives each field's
default, and an omitted `compute` or omitted field takes it.

| Field | Type | Meaning |
|---|---|---|
| `memory_pages` | `u32` | Linear memory in 64 KiB pages, from 1 through 65536. The module's memory never grows. It holds the activation stack, the cleanup reserve, the wire buffer, static data and the heap. The heap holds the [state](cli.md#compute-export-roles) of an artifact that names one, so the pages bound the state a machine can hold. |
| `stack_bytes` | `u32` | Activation stack. A call chain that needs more fails with [`Stack`](failure.md#fail-17-stack-exhaustion). |
| `cleanup_bytes` | `u32` | Bytes past the activation stack that only cleanup after a failure may use. |
| `wire_bytes` | `u32` | Maximum encoded input or result frame in bytes, from 1 through 1073741824 (1 MiB by default). Emitted as `wireBytes` in the module descriptor and enforced on both encoded inputs and encoded results. |

Admission refuses `wire_bytes` outside 1 through 1073741824 with a
`compute.wire_bytes:` diagnostic. Admission also refuses a profile whose stack, cleanup reserve, wire
buffer and static data do not fit in `memory_pages`. The diagnostic starts with
`compute.memory_pages:` and states the bytes the pages hold. The profile is
part of the artifact's identity and is outside canonical library content.

A Wasm32 module keeps every activation on this one stack. Each function's entry
charges its frame, its locals and a fixed amount for the call itself, so call
depth stays bounded even where a frame holds nothing in linear memory. The module
reserves a fixed room below the stack for leaf calls whose frames are at most
4096 bytes, and those run without a check. A native compute library proves its
caller stack from its emitted code and publishes it as `HC_STACK_BYTES`
([stack requirement](sdk.md#stack-requirement)).

### Tests

The [`Tests`, `TestRun`, and `GrantChange` schemas][pkg-schema] declare
the following fields.

| Field | Type | Meaning |
|---|---|---|
| `sources` | `Map[String, String]` | Additional source file paths or glob/exclude patterns (`*`, `**`, `?`, `!exclude`) mapped to module paths (`""` derives from `tests/` layout) for this package's own tests. Glob traversal honors `.gitignore` and resolves deterministically without pinning local files in `hirsel.lock`. A test file can join a source module or form its own module. |
| `dependencies` | `Option[Map[String, Dependency]]` | Additional bindings visible only in the files listed in `tests.sources`, including when production files share the module. Bindings use the [same forms](#dependency-bindings) as `dependencies`. An alias cannot be declared in both maps. |
| `root_limit` | `Option[u64]` | [Root allowance for each test child](../launch-settings.md#tests-root-limit). |
| `grants` | `List[Grant]` | [Execution grants](#grants) for the suite. |
| `runs` | `Map[String, TestRun]` | Overrides keyed by full test definition path, such as `local/app@1/tests/test_twice`. An unknown test is refused. |
| `refusals` | `Option[List[String]]` | [Refusal case](programs.md#refusal-cases) files, each a `.hirsel` path under the path rules that no other field of the manifest lists. A case is not a module of the package, and checks, builds and archives of the package do not read it. |
| `run_suites` | `Option[List[String]]` | Fixture files whose `// expect: run` lines `hirsel test` reads as [run-directive cases](cli-tools.md#run-directive-suites), each a `.hirsel` path under the path rules that no other field of the manifest lists. A suite is not a module of the package. |

`TestRun.root_limit: Option[u64]` supplies [the allowance for one test](../launch-settings.md#tests-runs-root-limit).
`TestRun.grant_change: Option[GrantChange]` inherits the suite's grants when omitted.
Use `ReplaceAll(List[Grant])` to replace every grant,
`ReplaceDirs(List[Directory])` to replace only directory grants, or
`ReplaceNonDir(List[NonDirGrant])` to replace only the other grants.
`Add(List[Grant])` appends each grant absent from the suite in the order written.
`Remove(List[Grant])` removes every matching suite entry and preserves the order of the rest.
Both compare complete typed entries before interpreting the grants.
A test with a `places.Seed` parameter may choose its child's application key and seed body
with `TestRun.place_seed: Option[PlaceSeed]`. Both fields are `Bytes` and default to empty
when the test omits `place_seed`, and `places.seed_place` then fails the test.
For each `places.Places` parameter, the harness pins the code and selects the `Packed` room
by default. `TestRun.open_places: Option[List[String]]` lets the named parameters accept
`publish`. Independently, `TestRun.process_places: Option[List[String]]` selects the `Process`
room for the named parameters. Each list must name distinct `places.Places` parameters of the
test. See [the places service](launch.md#launcher-services).
`TestRun.group: Option[String]` puts the test in a named group. An ordinary run leaves it out
([Test groups](cli-tools.md#test-groups)).
A test with a `sealed:` source supplies a fixture for each bound `Cred` or `Secret`
in `TestRun.sealed_creds: Option[Map[String, String]]`. Each key names a parameter and
each path starts at the package manifest's directory. A `Cred` file contains credential
JSON. A `Secret` file contains the raw bytes required by its policy. The runner sends
the fixtures over `HIRSEL_SECRET_RIGHTS` under the exact declared policies. Unknown,
missing and non-sealed parameters are refused.

Test-only dependencies are outside canonical library content. A test compilation uses
its selected member's test bindings, not the test bindings of its dependencies.
See [the test lock](packages.md#8-hirsellock) for resolution and lock flags.

### Grants

The [`Grant`, `NetRule`, `Binding`, and `DirectoryKind` schemas][grant-schema]
define grant values. The [`Directory` and `NonDirGrant` schemas][pkg-schema]
define the two subsets used by test overrides.

| Form | Fields and meaning |
|---|---|
| `Dir(String)` | Writable directory path. Directory grants are supplied in parameter order. |
| `ReadOnlyDir(String)` | Read-only directory path. The directory must already exist. |
| `ReadOnlyDirView(String)` | Read-only directory path with the `ReadLinkData` and `ClassifyExecutable` rights. Program grants only. See [entry grants](capabilities.md#cap-4-entry-grants). |
| `DirView(path: String, read_only: bool, rights: List[DirRight])` | Path grant with a list of extra rights. Program grants only. See [entry grants](capabilities.md#cap-4-entry-grants). |
| `InstalledDir(String)` | Read-only directory beneath the installation root, the directory that holds the running image. `.` or a relative path without `.` or `..` components. See [installed directories](launch.md#installed-directories). |
| `ScopedDir` | Writable directory. `kind: DirectoryKind` is `ConfigDir`, `CacheDir`, `DataDir` or `StateDir`. `app: String` names the application. |
| Bare cases | `Compiler`, `Clock`, `Random`, `Tasks`, `Stdin`, `Stdout`, `Stderr`, `Args`, `Process`, `HostExec`, `ControllingTerminal`, `Telemetry`, `Handover`. |
| `Disclose(String)` | Named plaintext delivery rule. See [plaintext delivery](secret.md#secret-7-plaintext-delivery). |
| `Cores(u32)` | Whole dedicated cores. A zero grant gives an empty capability. |
| `Net(NetRule)` | A [network rule](#network-rules). |
| `Env(List[String])` | Environment names. `Program.grants` may hold several, and the program gets the names of all of them. A name listed twice is refused. |
| `Secret` | `parameter: String`, `source: Binding` and `policy: String`. `Binding` is `Environment(String)`, `File(String)`, `LinkedFile(String)`, `FileDescriptor(String)` or `Sealed(String)`. See [TLS-5](tls.md#tls-5-secrets) for source rules. |
| `Cred` | `parameter: String`, `source: String` and `policy: String`. |
| `Foreign(String)` | Foreign interface approval. |
| `Loader(String)` | Named pool for a [Loader binding](launch.md#release-recipe-and-host-assembly). |
| `Places` | `parameter: String` and `class: String` grant the program one approved Place class. |
| `Ref` | `parameter: String` and `entry: String` grant a serving execution one typed `places.Ref[A, R]` to that entry. The assignment names the birth. |
| `Exec` | `policy: String` and `profiles: List[String]` select [process execution policy](exec.md). |
| `InstalledExec` | As `Exec`, with `policy` a path beneath the installation root, the directory that holds the running image. See [installed policies](exec.md#installed-policies). |

Program grant paths that are relative resolve where the executable starts.
In local tests, a relative `Dir` resolves inside the test's isolated working
directory. A relative `ReadOnlyDir` or `Exec` policy file resolves from the directory
where `hirsel test` was invoked. A relative `Secret` `File` resolves from the package
manifest's directory, wherever the command runs. A matching `--grant Secret:…` repeats
the manifest's path as written. `build` leaves a program's `Secret` unbound, and `run` binds it
only when a matching `--grant Secret:…` or the App's approval allows it. When `Program.grants` is
present, the CLI refuses competing `--dir` and `--grant` arguments. Foreign and Exec approvals still
follow the CLI merge rules. See [entry grants](capabilities.md#cap-4-entry-grants)
and [test authority](programs.md#prog-4-tests) for capability rules.

#### Network rules

`Net(Loopback)` grants TCP listen and connect on IPv4 `127.0.0.0/8`, ports 0–65535.

The [`NetRule` schema][grant-schema] declares these payloads. The [Net chapter](net.md)
defines the meaning and validity of each rule.

| Case | Payload |
|---|---|
| `Listen`, `UdpBind` | `cidr: String`, `first_port: u16`, `last_port: u16`. |
| `Connect`, `UdpSend` | The same three fields plus `except: Option[String]`, a comma-separated list of CIDRs or `non-global` (NET-6). |
| `UnixRoot`, `UnixListen`, `UnixConnect`, `UnixBind`, `UnixSend` | `label: String`, `path: String`. |
| `Resolve`, `Tls`, `TlsClient` | One positional `String`, which may name [program settings](#program-settings). |

#### Program settings

`Program.settings` declares the hosts and ports that the program's network rules leave open.
A `Host` is one exact lower-case DNS name. A `Port` is one port from 1 through 65535.
A setting's name is lower-case letters, digits and `_`, and starts with a letter.

```hdata
Program(
    settings: Some([("host", Host), ("port", Port)]),
    grants: Some([
        Net(Resolve("{host}")),
        Net(Tls("{host} {port} System")),
        Net(Resolve("*.storage.example")),
    ]),
)
```

`{NAME}` stands for the whole host or the whole port range of a `Resolve`, `Tls` or
`TlsClient` rule. No other part of a rule and no other grant can name a setting.
[`--set program.NAME=VALUE`](cli.md#fixing-hosts-ports-and-directories-in-a-build) gives the
value, and every other rule stays as the manifest writes it. A `Port` value `8443` makes the
range `8443-8443`. `hirsel check` checks the rules without values.

### Foreign modules

The [package schema][pkg-schema] defines three `ForeignModule` providers,
`Native(symbols: String, thread: Option[Thread], archives: List[ArchiveFile])`,
`System(symbols: String, thread: Option[Thread], targets: List[SystemTarget])` and
`Wasm(symbols: String, file: String, sha256: String, imports: Option[Map[String, String]], export: Option[Map[String, String]], byte_results: Option[Map[String, ByteResult]], imported_memory: Option[PrivateMemory], allocator: Option[Allocator], loans: Option[String], memory: Option[String], initialize: Option[String], instances: Option[Instances])`.
A Wasm row's `imports` maps each Wasm import namespace to an ordinary source module
of the same package, empty when omitted, and the optional `export`, `byte_results`,
`imported_memory`, `allocator`, `loans`, `memory`, `initialize`, and `instances` fields
configure exported names, byte-returning buffers, private imported memory, linear-memory
allocation, loan policies, initialization, and instance pooling
([FFI-11](foreign.md#ffi-11-a-wasm-module-is-admitted-by-its-pin-and-its-shape)).
The compiler builds rows with `symbols`, `file`, `sha256` and `instances: Some(Task)`. It
refuses every other field and instance mode at the row
([FFI-10](foreign.md#ffi-10-wasm-modules-and-their-build)).

For both native providers, `Thread` is `Any`, `Own` or `Initial`, and an omitted `thread` is `Any`.
Each `SystemTarget` requires `target: String`, `system: List[String]` and
`bindings: List[(String, String)]`, and takes `bundle: Option[List[BundleLibrary]]`, its
bundle libraries, empty when omitted. The optional field `callbacks: Option[List[String]]`
declares the ordered contracts of the Windows `com.open`, `system32.call` and `win32.session.open`
bindings (FFI-2).
The target is a full triple. Each pair names a local
header and its exact toolchain binding ID. The system list names all libraries its plans
require, including hidden imports. Rows, libraries and bindings are ordered bytewise by
target, library name and local header name respectively. Duplicate keys are errors.
A `System` row has no file, digest or archives. [FFI-2](foreign.md#ffi-2-foreign-modules)
defines coverage and [FFI-5](foreign.md#ffi-5-argument-and-result-types) defines header matching.

Each `ArchiveFile` requires `target: String`, `file: String` and `sha256: String`,
and takes `system: Option[List[String]]`, the row's system libraries, and
`bundle: Option[List[BundleLibrary]]`, its bundle libraries, each empty when omitted.
`BundleLibrary` requires `path: String` and `symbols: List[String]`.
See [FFI-2](foreign.md#ffi-2-foreign-modules) and
[FFI-10](foreign.md#ffi-10-wasm-modules-and-their-build) for module,
file, symbol and pin checks.

### Manifest refusals

Before schema decoding, the package loader pre-reads `min_hirsel` from each package record
with the bounded literal reader of [Project toolchain](#project-toolchain). The reader
accepts a `Package` or `Workspace` root of any schema generation and decodes only that
field; other fields may use later labels, types and constructors. A well-formed minimum
that the running compiler does not satisfy refuses the command under
[MIN-4](packages.md#minimum-hirsel) before the schema is applied. Every later package
schema keeps this field, name and spelling at the top level of its package record.

After schema decoding, the package loader checks names, versions, paths,
identities, and settings. Passing schema decoding alone does not validate
a project. For instance, `sources: []` has the right type but the loader
refuses a package with no source files. [Package diagnostics](packages.md#9-diagnostics)
list the refusals from manifest validation and resolution. [Manifest validation][manifest-loader].

## Project toolchain

The optional `toolchain: Option[ToolchainPin]` field belongs to the top-level
`pkg_v1.Package` of a standalone package or to the owning `pkg_v1.Workspace`.
Omission and `None` both mean the manifest supplies no pin. A workspace member
or an embedded `root_package` that declares its own pin is refused. The
package loader enforces ownership when resolving or packing the workspace.

```hdata
pkg_v1.Workspace(
    members: ["app"],
    toolchain: Some(ToolchainPin(
        request: "pre",
        release: "1.0.0-pre.2",
        record_sha256: "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    )),
)
```

The example digest illustrates the spelling. The three strings record one
decision. `request` is a published selector as defined in the CLI specification.
`release` is its exact SemVer without a leading `v`. `record_sha256` is the
64-digit lowercase hexadecimal SHA-256 of the signed record's original payload
bytes. Every host uses this same pin. A commit request also binds the full
source commit. The reader refuses a malformed or contradictory decision.
Local paths and private overrides belong in user-owned state.

The launcher parses bounded HDATA literal syntax, selects the package or
workspace nominal root, and decodes only its top-level `toolchain` field.
Other fields may use later labels, types and constructors. A duplicate
`toolchain`, invalid literal or exceeded reader limit fails discovery.
The selected compiler validates the complete project. The launcher refuses
a pinned release older than the first compiler supporting this field and
names the release and minimum in its diagnostic.

The pin selects an executable. It contributes no bytes to package content
or to the derivation of `hirsel.lock`. Package inputs and published bindings
continue to use the package specification. [Package identity](packages.md)
A pinned compiler that does not satisfy a member's `min_hirsel` is refused by that
compiler under MIN-4, which names `hirsel toolchain pin --update` and the manifest holding
the pin.

## Host dedicated cores

The optional `host.cores` record in `host_v1.Host` has two unsigned 32-bit fields.
`dedicated` defaults to 0 and offers that many whole physical cores to the host's
Process rooms. The launcher must still leave a general pool after excluding
those cores and their SMT siblings. `spin_us` defaults to 50. It bounds how long
a leased shard polls while its Unit is parked before sleeping. Zero parks
immediately. Idle unleased shards always sleep. Neither setting grants a
program authority. See [Dedicated cores](launch.md#dedicated-cores).

## Other HDATA documents

Other consumers choose their own roots. Workspace lockfiles (`hirsel.lock`) use
the [`pkg_v1.Lock` root][pkg-schema] ([Packages §8](packages.md#8-hirsellock)).
The [user CLI configuration](cli.md) and [operator settings](settings.md) have
their own field and validation rules. Store's workload tools read `workloads.hdata`
with the [`workloads_v1.Config` root][workloads-schema].

### Private Git credentials

Only the operator's `user_v1.Config` (`$XDG_CONFIG_HOME/hirsel/config.hdata`,
or `~/.config/hirsel/config.hdata`) accepts `git_auth`. The list defaults to `[]`.
For example:

```hdata
user_v1.Config(
    routes: [],
    git_auth: [
        GitAuth(repository: "https://git.example/owner/lib.git", credential: BearerFile("/home/alice/.config/hirsel/git-bearer")),
        GitAuth(repository: "https://git.example/owner/other.git", credential: BasicTokenFile(user: "ci", file: "/home/alice/.config/hirsel/git-password")),
    ],
)
```

`BearerFile` supplies a Bearer token. `BasicTokenFile` uses the file's token as
its password and a public username that is nonempty and contains no colon or
control character. A path must be absolute. On use the file must open without
following a final symlink, be a regular file owned by the user running the
command with no group or other access, and be at most 16 KiB. After removing at
most one final LF or CRLF, it must contain a nonempty printable ASCII token
without whitespace.

Copy a mounted secret into a directory of the user who runs `hirsel`, and name the
copy in `git_auth`:

```sh
install -m 600 /run/secrets/git-bearer ~/.config/hirsel/git-bearer
```

The mounted file itself is refused when it is a link, belongs to root or is readable by
all, because then someone other than that user can replace or read the token. The refusal
names the file, what is wrong and the command that corrects it.

An entry matches the entire HTTPS repository path (including any `.git`),
case-insensitive ASCII host and effective port. Duplicate routes are refused.
The URL cannot contain user information, a query or fragment, percent escapes,
backslashes, or empty, `.` or `..` path components. See
[Git sources](packages.md#git-sources) for when a route can be used.

[input]: ../../compiler/hirsel-source/lex.hirsel
[data-parser]: ../../compiler/hirsel-source/hdata.hirsel
[scalar-reader]: ../../compiler/hirsel-source/number.hirsel
[data-reader]: ../../compiler/hirsel-source/schema.hirsel
[data-limits]: ../../compiler/hirsel-source/hdata.hirsel
[data-editor]: ../../compiler/hirsel-cli-args/dep_edit_core.hirsel
[project-roots]: ../../compiler/hirsel-app-and-deps/dp_workspace.hirsel
[pkg-schema]: ../../config/schema/schemas/pkg_v1.hirsel
[grant-schema]: ../../config/schema/schemas/grants.hirsel
[manifest-loader]: ../../compiler/hirsel-cli-args/pkg_capture.hirsel
[inventory]: ../../core/programs/toolchain-packages.hdata
[workloads-schema]: ../../config/schema/schemas/workloads_v1.hirsel

### Deployment declarations

Hosted release composition, serving sites, memory limits, class bindings,
retention, placement and staged assets are
declared in [`app.hirsel`](app.md#app-8-hosted-release-and-durable-identity)
rather than in `hirsel.hdata` ([APP-9](app.md#app-9-single-authoring-surface)).
`Program.grants` in `hirsel.hdata` remains the sole source of requested program
authority, and operator settings supply sealed secret names, tenancy, trusted
publisher approval, and target selection.

When a hosted root stages immutable release files (`app.assets`),
the CLI captures local trees (preserving dotfiles such as `.well-known/` and
`.svelte-kit/` and refusing symbolic links) and streams content-addressed blobs
independently of `host.operator.source_bytes`. Targets cannot shadow one
another or collide under ASCII case folding. Staging grants no authority and
defines no routes. The host materializes each generation read-only (`0o444`
files, `0o555` directories) named by the manifest's SHA-256 and opens matching
relative `ReadOnlyDir` grants only in that tree, refusing `..` traversal while
leaving absolute, `.`, and writable grants outside the tree.

Desired rows are keyed by App member key (or by package name for a standalone
Place). Their SHA-256 covers the UTF-8 JSON encoding of the pair
`["hirsel.deploy.desired.v1", rows]`, with object keys in sorted order and HDATA
integers in their decimal projection. Explicit target and memory settings take
part in lowering. Host allocation occurs after this step. The host separately
binds approval to the request, catalog, observed predecessor, and reviewed facts.
